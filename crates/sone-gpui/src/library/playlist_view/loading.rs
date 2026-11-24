use gpui_kit::*;
use sone_store::{OfflineCollection, TrackList};
use sone_sync::{CollectionChanged, CollectionKind};
use tidal_client::tidal_api::{PlaylistItemsPage, TidalTrack};

use super::PlaylistView;
use crate::backend::AppState;
use crate::collection::{Library, PlaylistItemRemoved};
use crate::navigation::PlaylistSummary;

const PAGE_SIZE: u32 = 100;

#[derive(Default)]
struct ItemList {
    tracks: Vec<TidalTrack>,
    server_indices: Vec<u32>,
    etag: Option<String>,
}

impl ItemList {
    fn append(&mut self, page: PlaylistItemsPage, is_first_page: bool) {
        self.etag = match page.etag {
            etag if is_first_page => etag,
            etag if etag == self.etag => etag,
            _ => None,
        };
        for item in page.items {
            self.server_indices.push(item.index);
            self.tracks.push(item.track);
        }
    }
}

impl PlaylistView {
    pub fn load_tracks(&mut self, cx: &mut Context<Self>) {
        let is_reload = !self.tracks.is_empty();
        let is_first_load = self.is_loading || !is_reload;
        self._load_task = Some(cx.spawn(async move |this, cx| {
            let mut list = ItemList::default();
            let mut offset = 0;
            loop {
                let Ok(request) = this.update(cx, |this, cx| this.request_page(offset, cx)) else {
                    return;
                };
                let page = match request.await {
                    Ok(page) => page,
                    Err(message) => {
                        log::warn!("[playlist] tracks failed to load: {message}");
                        this.update(cx, |this, cx| this.fail_loading(message, is_first_load, cx))
                            .ok();
                        return;
                    }
                };
                let item_count = page.item_count;
                let is_done = item_count == 0 || offset + item_count >= page.total_number_of_items;
                list.append(page, offset == 0);
                offset += item_count;
                let is_shown = is_done || !is_reload;
                let is_alive = this
                    .update(cx, |this, cx| {
                        if is_shown {
                            this.show_items(&list, is_done, is_first_load, cx);
                        }
                    })
                    .is_ok();
                if is_done || !is_alive {
                    return;
                }
            }
        }));
    }

    fn request_page(
        &self,
        offset: u32,
        cx: &App,
    ) -> impl std::future::Future<Output = Result<PlaylistItemsPage, String>> {
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let playlist_id = self.playlist.uuid.clone();
        let request = state.spawn(async move {
            client
                .get_playlist_items_page(&playlist_id, offset, PAGE_SIZE)
                .await
        });
        async move {
            request
                .await
                .and_then(|result| result.map_err(|e| e.to_string()))
        }
    }

    fn show_items(
        &mut self,
        list: &ItemList,
        is_done: bool,
        is_first_load: bool,
        cx: &mut Context<Self>,
    ) {
        if is_first_load {
            let source_id = self.playlist.uuid.clone();
            self.player.update(cx, |player, _| {
                player.extend_source(&source_id, &list.tracks)
            });
        }
        self.tracks = list.tracks.clone();
        self.server_indices = list.server_indices.clone();
        self.etag = list.etag.clone();
        self.error = None;
        self.is_from_store = false;
        if is_done {
            self.is_loading = false;
            let store = Library::global(cx).read(cx).collection().clone();
            let (uuid, etag) = (self.playlist.uuid.clone(), self.etag.clone());
            cx.background_executor()
                .spawn(async move {
                    if let Err(e) = store.store().set_playlist_etag(&uuid, etag.as_deref()) {
                        log::warn!("[playlist] {e}");
                    }
                })
                .detach();
        }
        cx.notify();
    }

    fn fail_loading(&mut self, message: String, is_first_load: bool, cx: &mut Context<Self>) {
        if !is_first_load {
            self.is_loading = false;
            cx.notify();
            return;
        }
        let collection = Library::global(cx).read(cx).collection().clone();
        let offline_collection = OfflineCollection::Playlist(self.playlist.uuid.clone());
        let read_task = cx
            .background_executor()
            .spawn(async move { collection.store().track_list(&offline_collection) });
        self._load_task = Some(cx.spawn(async move |this, cx| {
            let list = read_task.await.unwrap_or_else(|e| {
                log::warn!("[playlist] {e}");
                None
            });
            this.update(cx, |this, cx| {
                this.is_loading = false;
                match list {
                    Some(list) => this.show_stored_list(&list),
                    None => this.error = Some(message.into()),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn show_stored_list(&mut self, list: &TrackList) {
        let stored_tracks = list.tracks.iter().filter_map(|listed| {
            let track: TidalTrack = serde_json::from_value(listed.item.clone()).ok()?;
            Some((track, listed.position))
        });
        (self.tracks, self.server_indices) = stored_tracks.unzip();
        self.etag = None;
        self.error = None;
        self.is_from_store = true;
    }

    pub(super) fn follow_connection(&mut self, is_unreachable: bool, cx: &mut Context<Self>) {
        let was_unreachable = std::mem::replace(&mut self.is_unreachable, is_unreachable);
        if self.is_from_store && was_unreachable && !is_unreachable {
            self.load_tracks(cx);
        }
    }

    pub(super) fn handle_change(&mut self, change: &CollectionChanged, cx: &mut Context<Self>) {
        let is_updated = change.kind == CollectionKind::Library
            && change.changes.updated_ids.contains(&self.playlist.uuid);
        if is_updated {
            self.load_summary(cx);
            self.load_tracks(cx);
        }
    }

    pub(super) fn handle_removal(&mut self, removal: &PlaylistItemRemoved, cx: &mut Context<Self>) {
        let position = self
            .server_indices
            .iter()
            .position(|index| *index == removal.index)
            .filter(|_| removal.uuid == self.playlist.uuid);
        let Some(position) = position else {
            return;
        };
        self.tracks.remove(position);
        self.server_indices.remove(position);
        for index in &mut self.server_indices[position..] {
            *index -= 1;
        }
        self.etag = None;
        if self.is_loading {
            self.load_tracks(cx);
        }
        cx.notify();
    }

    fn load_summary(&mut self, cx: &mut Context<Self>) {
        let collection = Library::global(cx).read(cx).collection().clone();
        let uuid = self.playlist.uuid.clone();
        let read_task = cx
            .background_executor()
            .spawn(async move { collection.store().playlist(&uuid) });
        self._summary_task = Some(cx.spawn(async move |this, cx| match read_task.await {
            Ok(Some(playlist)) => {
                this.update(cx, |this, cx| {
                    this.playlist = PlaylistSummary::from(&playlist);
                    cx.notify();
                })
                .ok();
            }
            Ok(None) => {}
            Err(e) => log::warn!("[playlist] {e}"),
        }));
    }
}
