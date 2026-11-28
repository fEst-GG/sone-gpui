use gpui_kit::*;
use sone_store::{OfflineCollection, TrackList};
use sone_sync::{CollectionChanged, CollectionKind};
use tidal_client::tidal_api::{PlaylistItemsPage, TidalTrack};

use super::list::LEADING_ITEM_COUNT;
use super::PlaylistView;
use crate::backend::AppState;
use crate::collection::{Library, PlaylistItemRemoved};
use crate::navigation::PlaylistSummary;
use crate::pages::loading::PageError;

const PAGE_SIZE: u32 = 100;
const CENTERING_TRAILING_ROWS: usize = 20;

pub(super) fn request_page(
    uuid: String,
    offset: u32,
    cx: &App,
) -> impl std::future::Future<Output = Result<PlaylistItemsPage, PageError>> {
    let state = AppState::global(cx);
    let client = state.tidal_client.clone();
    let request = state.spawn(async move {
        client
            .get_playlist_items_page(&uuid, offset, PAGE_SIZE)
            .await
    });
    async move {
        request
            .await
            .map_err(PageError::from)
            .and_then(|result| result.map_err(PageError::from))
    }
}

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
                let Ok(request) = this.update(cx, |this, cx| {
                    request_page(this.playlist.uuid.clone(), offset, cx)
                }) else {
                    return;
                };
                let page = match request.await {
                    Ok(page) => page,
                    Err(error) => {
                        log::warn!("[playlist] tracks failed to load: {}", error.message);
                        this.update(cx, |this, cx| this.fail_loading(error, is_first_load, cx))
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
                            this.show_items(&list, offset, is_done, is_first_load, cx);
                        }
                    })
                    .is_ok();
                if is_done || !is_alive {
                    return;
                }
            }
        }));
    }

    fn show_items(
        &mut self,
        list: &ItemList,
        end_offset: u32,
        is_done: bool,
        is_first_load: bool,
        cx: &mut Context<Self>,
    ) {
        self.tracks = list.tracks.clone();
        self.server_indices = list.server_indices.clone();
        self.etag = list.etag.clone();
        self.arrange();
        if is_first_load {
            self.queued_offset = self.queued_offset.max(end_offset);
            let source_id = self.playlist.uuid.clone();
            let tracks = self.tracks.clone();
            self.player.update(cx, |player, cx| {
                player.extend_source("playlist", &source_id, &tracks, cx)
            });
        }
        self.error = None;
        self.is_from_store = false;
        self.start_track_focus(is_done, cx);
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

    fn fail_loading(&mut self, error: PageError, is_first_load: bool, cx: &mut Context<Self>) {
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
                    None => this.error = Some(error),
                }
                this.arrange();
                this.start_track_focus(true, cx);
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn start_track_focus(&mut self, is_complete: bool, cx: &mut Context<Self>) {
        let Some(track_id) = self.focus.requested_id() else {
            return;
        };
        let position = self.tracks.iter().position(|track| track.id == track_id);
        let has_rows_below =
            position.is_some_and(|position| self.tracks.len() - position > CENTERING_TRAILING_ROWS);
        let is_ready = is_complete || (has_rows_below && self.sort.is_none());
        if !is_ready {
            return;
        }
        let scroll = self.scroll_handle.base_handle();
        let top_inset = self.sticky_height(cx);
        if self.focus.start(position.is_some(), scroll, top_inset, cx) {
            let item = LEADING_ITEM_COUNT + position.unwrap_or_default();
            self.scroll_handle
                .scroll_to_item(item, ScrollStrategy::Center);
        }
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

    pub(super) fn follow_sync(&mut self, sync_count: usize, cx: &mut Context<Self>) {
        let is_synced_since = std::mem::replace(&mut self.sync_count, sync_count) != sync_count;
        if self.is_from_store && is_synced_since {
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
        for index in &mut self.server_indices {
            if *index > removal.index {
                *index -= 1;
            }
        }
        self.etag = None;
        if self.is_loading {
            self.load_tracks(cx);
        }
        self.refresh_matches();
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
