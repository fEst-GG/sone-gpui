use std::future::Future;

use sone_core::SoneError;
use sone_store::{FolderEntry, FolderItem, ItemChanges, Playlist, StoreError, ROOT_FOLDER_ID};
use tidal_client::tidal_api::{OnDupes, TidalPlaylist};

use crate::event::CollectionKind;
use crate::pass::SyncScope;
use crate::schedule::SyncTrigger;
use crate::{Collection, CollectionError};

#[derive(Debug, Clone, Default)]
pub struct NewPlaylist {
    pub title: String,
    pub description: String,
    pub is_public: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistItemRef {
    pub index: u32,
    pub track_id: u64,
    pub etag: Option<String>,
}

fn format_access(is_public: bool) -> &'static str {
    if is_public {
        "PUBLIC"
    } else {
        "UNLISTED"
    }
}

struct LibraryEdit<'a>(&'a Collection);

impl<'a> LibraryEdit<'a> {
    fn begin(collection: &'a Collection) -> Self {
        collection.pending_edits.begin_library();
        Self(collection)
    }
}

impl Drop for LibraryEdit<'_> {
    fn drop(&mut self) {
        self.0.pending_edits.settle_library();
        self.0
            .requester
            .request(SyncTrigger::EditSettled(SyncScope::Library));
    }
}

impl Collection {
    pub(crate) async fn edit_library<T>(
        &self,
        request: impl Future<Output = Result<T, CollectionError>>,
        apply: impl FnOnce(&T) -> Result<ItemChanges, StoreError>,
    ) -> Result<T, CollectionError> {
        let _library_guard = self.library_lock.lock().await;
        let _edit = LibraryEdit::begin(self);
        let value = request.await?;
        let changes = apply(&value)?;
        self.emit_changes(CollectionKind::Library, changes);
        Ok(value)
    }

    pub async fn create_playlist(&self, draft: &NewPlaylist) -> Result<Playlist, CollectionError> {
        let creator_id = self.user_id()?;
        let request = async {
            let playlist = self
                .client
                .create_playlist(
                    &draft.title,
                    &draft.description,
                    format_access(draft.is_public),
                )
                .await?;
            Ok(self.describe_new_playlist(draft, playlist, creator_id)?)
        };
        self.edit_library(request, |playlist| {
            self.store.insert_folder_entry(
                ROOT_FOLDER_ID,
                &FolderEntry {
                    item: FolderItem::Playlist(playlist.clone()),
                    added_at: playlist.last_modified.clone(),
                },
            )
        })
        .await
    }

    fn describe_new_playlist(
        &self,
        draft: &NewPlaylist,
        playlist: TidalPlaylist,
        creator_id: u64,
    ) -> Result<Playlist, StoreError> {
        Ok(Playlist {
            uuid: playlist.uuid,
            title: draft.title.clone(),
            description: Some(draft.description.clone()).filter(|text| !text.is_empty()),
            number_of_tracks: Some(0),
            number_of_videos: Some(0),
            creator_id: Some(creator_id),
            is_public: draft.is_public,
            last_modified: self.store.current_time()?,
            ..Playlist::default()
        })
    }

    pub async fn update_playlist(
        &self,
        uuid: &str,
        title: &str,
        description: &str,
        is_public: bool,
    ) -> Result<(), CollectionError> {
        let request = async {
            self.client
                .update_playlist(uuid, title, description, format_access(is_public))
                .await?;
            Ok(())
        };
        self.edit_library(request, |_| {
            self.change_playlist(uuid, |playlist| {
                playlist.title = title.to_string();
                playlist.description =
                    Some(description.to_string()).filter(|text| !text.is_empty());
                playlist.is_public = is_public;
            })
        })
        .await
    }

    pub async fn delete_playlist(&self, uuid: &str) -> Result<(), CollectionError> {
        let request = async { Ok(self.client.delete_playlist(uuid).await?) };
        self.edit_library(request, |_| self.store.remove_folder_entry(uuid))
            .await
    }

    pub async fn add_tracks(
        &self,
        uuid: &str,
        track_ids: &[u64],
        on_dupes: OnDupes,
    ) -> Result<Vec<u64>, CollectionError> {
        let request = async {
            Ok(self
                .client
                .add_tracks_to_playlist(uuid, track_ids, on_dupes)
                .await?)
        };
        self.edit_library(request, |added_ids: &Vec<u64>| {
            self.change_playlist(uuid, |playlist| {
                let count = playlist.number_of_tracks.unwrap_or(0) + added_ids.len() as u32;
                playlist.number_of_tracks = Some(count);
            })
        })
        .await
    }

    pub async fn remove_playlist_item(
        &self,
        uuid: &str,
        item: &PlaylistItemRef,
    ) -> Result<(), CollectionError> {
        let request = async {
            let etag = match &item.etag {
                Some(etag) => etag.clone(),
                None => self.verify_item(uuid, item).await?,
            };
            Ok(self
                .client
                .remove_playlist_items(uuid, &etag, &[item.index])
                .await?)
        };
        self.edit_library(request, |_| {
            self.change_playlist(uuid, |playlist| {
                let count = playlist.number_of_tracks.unwrap_or(0).saturating_sub(1);
                playlist.number_of_tracks = Some(count);
            })
        })
        .await
    }

    async fn verify_item(
        &self,
        uuid: &str,
        item: &PlaylistItemRef,
    ) -> Result<String, CollectionError> {
        let page = self
            .client
            .get_playlist_items_page(uuid, item.index, 1)
            .await?;
        let is_same_item = page
            .items
            .first()
            .is_some_and(|current| current.track.id == item.track_id);
        match page.etag {
            Some(etag) if is_same_item => Ok(etag),
            _ => Err(SoneError::Api {
                status: 412,
                body: "the playlist has other items".into(),
            }
            .into()),
        }
    }

    fn change_playlist(
        &self,
        uuid: &str,
        change: impl FnOnce(&mut Playlist),
    ) -> Result<ItemChanges, StoreError> {
        let Some(mut playlist) = self.store.playlist(uuid)? else {
            return Ok(ItemChanges {
                updated_ids: vec![uuid.to_string()],
                ..ItemChanges::default()
            });
        };
        change(&mut playlist);
        self.store.set_playlist_etag(uuid, None)?;
        self.store.save_playlist(&playlist)
    }
}

#[cfg(test)]
mod tests;
