use serde_json::Value;
use sone_core::{now_secs, ErrorKind, SoneError};
use sone_store::{ItemChanges, ListedTrack, OfflineCollection, TrackList, TrackListState};
use tidal_client::tidal_api::TidalTrack;

use super::{is_connection_lost, SyncMode};
use crate::event::CollectionKind;
use crate::payload::parse_playlist;
use crate::{Collection, CollectionError};

const PAGE_SIZE: u32 = 100;
const MAX_PAGES: u32 = 200;
// An empty page is asked for once more: a single one may be a fault of the server, and
// tracks missing from a list lose their files.
const EMPTY_PAGES_AT_END: u32 = 2;
const ALBUM_REFRESH_SECS: u64 = 24 * 60 * 60;

impl Collection {
    pub(super) async fn sync_track_lists(
        &self,
        user_id: u64,
        mode: SyncMode,
    ) -> Result<(), CollectionError> {
        let mut result = Ok(());
        for collection in self.store.offline_collections()? {
            let read_result = self.sync_track_list(user_id, &collection, mode).await;
            match read_result {
                Err(error) if is_connection_lost(&error) => return Err(error),
                Err(error) => {
                    log::warn!("[sync] an offline track list was not read: {error}");
                    if error.kind() != ErrorKind::Rejected {
                        result = Err(error);
                    }
                }
                Ok(()) => {}
            }
        }
        result
    }

    async fn sync_track_list(
        &self,
        user_id: u64,
        collection: &OfflineCollection,
        mode: SyncMode,
    ) -> Result<(), CollectionError> {
        let Some(state) = self.store.track_list_state(collection)? else {
            return Ok(());
        };
        let list = match collection {
            OfflineCollection::LovedTracks => None,
            OfflineCollection::Playlist(uuid) => self.read_playlist(uuid, &state, mode).await,
            OfflineCollection::Album(id) => self.read_album(*id, &state, mode).await,
        }
        .transpose();
        self.check_account(user_id)?;
        match list {
            Ok(Some(list)) => self.store_track_list(collection, &list),
            Ok(None) => Ok(()),
            Err(error) if is_deleted_playlist(collection, &error) => {
                self.store.disable_offline(collection)?;
                self.emit_removal(vec![collection.id()]);
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    fn store_track_list(
        &self,
        collection: &OfflineCollection,
        list: &TrackList,
    ) -> Result<(), CollectionError> {
        let stored_list = self.store.track_list(collection)?;
        let is_enabled = self
            .store
            .replace_track_list(collection, list, now_secs())?;
        if is_enabled && stored_list.as_ref() != Some(list) {
            self.emit_changes(
                CollectionKind::TrackLists,
                ItemChanges {
                    updated_ids: vec![collection.id()],
                    ..ItemChanges::default()
                },
            );
        }
        Ok(())
    }

    async fn read_playlist(
        &self,
        uuid: &str,
        state: &TrackListState,
        mode: SyncMode,
    ) -> Option<Result<TrackList, CollectionError>> {
        let is_unchanged =
            |revision: &str| mode == SyncMode::Delta && state.revision.as_deref() == Some(revision);
        match self.store.playlist(uuid) {
            Ok(Some(playlist)) if is_unchanged(&describe_revision(&playlist)) => return None,
            Ok(_) => {}
            Err(error) => return Some(Err(error.into())),
        }
        let header = match self.client.get_playlist_details(uuid).await {
            Ok(header) => header,
            Err(error) => return Some(Err(error.into())),
        };
        let revision = parse_playlist(&header, String::new())
            .as_ref()
            .map(describe_revision);
        if revision.as_deref().is_some_and(is_unchanged) {
            return None;
        }
        let tracks = self.list_playlist_tracks(uuid).await;
        Some(tracks.map(|tracks| TrackList {
            header,
            tracks,
            revision,
        }))
    }

    async fn list_playlist_tracks(&self, uuid: &str) -> Result<Vec<ListedTrack>, CollectionError> {
        let mut tracks = Vec::new();
        let mut offset = 0;
        let mut first_etag = None;
        let mut empty_page_count = 0;
        for _ in 0..MAX_PAGES {
            let page = self
                .client
                .get_playlist_items_page(uuid, offset, PAGE_SIZE)
                .await?;
            if offset == 0 {
                first_etag = page.etag.clone();
            }
            if page.etag != first_etag {
                return Err(SoneError::Api {
                    status: 412,
                    body: "the playlist changed while it was read".into(),
                }
                .into());
            }
            tracks.extend(
                page.items
                    .into_iter()
                    .map(|item| describe_track(item.index, &item.track)),
            );
            offset += page.item_count;
            if offset >= page.total_number_of_items {
                return Ok(tracks);
            }
            if page.item_count == 0 {
                empty_page_count += 1;
            }
            if empty_page_count >= EMPTY_PAGES_AT_END {
                log::warn!("[sync] a playlist ends before its stated length");
                return Ok(tracks);
            }
        }
        Err(make_endless_list_error())
    }

    async fn read_album(
        &self,
        id: u64,
        state: &TrackListState,
        mode: SyncMode,
    ) -> Option<Result<TrackList, CollectionError>> {
        let age_secs = now_secs().saturating_sub(state.synced_at_secs);
        if mode == SyncMode::Delta && age_secs < ALBUM_REFRESH_SECS {
            return None;
        }
        Some(self.list_album_tracks(id).await)
    }

    async fn list_album_tracks(&self, id: u64) -> Result<TrackList, CollectionError> {
        let album = self.client.get_album_detail(id).await?;
        let header = serde_json::to_value(album).map_err(SoneError::from)?;
        let mut tracks = Vec::new();
        let mut empty_page_count = 0;
        for _ in 0..MAX_PAGES {
            let offset = tracks.len() as u32;
            let page = self.client.get_album_tracks(id, offset, PAGE_SIZE).await?;
            if page.items.is_empty() {
                empty_page_count += 1;
            }
            tracks.extend(
                (offset..)
                    .zip(&page.items)
                    .map(|(position, track)| describe_track(position, track)),
            );
            let is_complete = tracks.len() as u32 >= page.total_number_of_items;
            if is_complete || empty_page_count >= EMPTY_PAGES_AT_END {
                return Ok(TrackList {
                    header,
                    tracks,
                    revision: None,
                });
            }
        }
        Err(make_endless_list_error())
    }
}

fn make_endless_list_error() -> CollectionError {
    SoneError::Parse("a track list has too many pages".into()).into()
}

fn describe_revision(playlist: &sone_store::Playlist) -> String {
    format!(
        "{}/{}/{}",
        playlist.last_modified,
        playlist.number_of_tracks.unwrap_or_default(),
        playlist.number_of_videos.unwrap_or_default()
    )
}

fn describe_track(position: u32, track: &TidalTrack) -> ListedTrack {
    ListedTrack {
        position,
        track_id: track.id,
        is_video: track.item_type.as_deref() == Some("video"),
        item: serde_json::to_value(track).unwrap_or(Value::Null),
    }
}

fn is_deleted_playlist(collection: &OfflineCollection, error: &CollectionError) -> bool {
    let is_missing = matches!(
        error,
        CollectionError::Api(SoneError::Api {
            status: 404 | 410,
            ..
        })
    );
    is_missing && matches!(collection, OfflineCollection::Playlist(_))
}

#[cfg(test)]
mod tests;
