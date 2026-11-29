mod failure;
mod header;
mod header_actions;
mod list;
mod loading;
mod queue_feed;
mod recommendations;
mod recommended;
mod rows;
mod sort;
mod sticky_header;

use gpui_kit::component::VirtualListScrollHandle;
use gpui_kit::*;
use sone_sync::PlaylistItemRef;
use tidal_client::tidal_api::TidalTrack;

use crate::collection::Library;
use crate::library::filter_input::{is_match, FilterChanged, FilterInput};
use crate::library::sort_menu::SortMenu;
use crate::library::track_sort::TrackSort;
use crate::menu::{PlaylistContext, TrackTarget};
use crate::navigation::{PlaylistSummary, ViewSelected};
use crate::offline::Downloads;
use crate::pages::loading::PageError;
use crate::pages::measure::MeasuredSize;
use crate::pages::track_focus::TrackFocus;
use crate::pages::ScrollAnchor;
use crate::playback::{is_video, PlaybackSource, Player};
use crate::smooth_scroll::SmoothScroll;

use recommendations::Recommendations;

pub struct PlaylistView {
    playlist: PlaylistSummary,
    is_user_playlist: bool,
    tracks: Vec<TidalTrack>,
    filter: Entity<FilterInput>,
    query: String,
    matches: Vec<usize>,
    sort: Option<TrackSort>,
    sort_menu: SortMenu,
    server_indices: Vec<u32>,
    etag: Option<String>,
    is_loading: bool,
    is_from_store: bool,
    sync_count: usize,
    queued_offset: u32,
    error: Option<PageError>,
    recommendations: Recommendations,
    player: Entity<Player>,
    scroll_handle: VirtualListScrollHandle,
    smooth_scroll: SmoothScroll,
    header_size: MeasuredSize,
    scroll_anchor: ScrollAnchor,
    focus: TrackFocus,
    _load_task: Option<Task<()>>,
    _summary_task: Option<Task<()>>,
    _sort_task: Option<Task<()>>,
    _recommendations_task: Option<Task<()>>,
    _player_observation: Subscription,
    _library_observation: Subscription,
    _downloads_observation: Subscription,
    _library_subscriptions: [Subscription; 2],
    _filter_subscription: Subscription,
}

impl EventEmitter<ViewSelected> for PlaylistView {}

impl PlaylistView {
    pub fn new(
        playlist: PlaylistSummary,
        is_user_playlist: bool,
        player: Entity<Player>,
        cx: &mut Context<Self>,
    ) -> Self {
        let player_observation = cx.observe(&player, |_, _, cx| cx.notify());
        let library = Library::global(cx);
        let library_observation = cx.observe(&library, |this: &mut Self, library, cx| {
            let sync_count = library.read(cx).sync_count();
            this.follow_sync(sync_count, cx);
            cx.notify();
        });
        let library_subscriptions = [
            cx.subscribe(&library, |this, _, change, cx| {
                this.handle_change(change, cx);
            }),
            cx.subscribe(&library, |this, _, removal, cx| {
                this.handle_removal(removal, cx);
            }),
        ];
        let scroll_handle = VirtualListScrollHandle::new();
        let filter = cx.new(|_| FilterInput::new("Filter playlist on title, artist or album"));
        let filter_subscription = cx.subscribe(&filter, |this, filter, _: &FilterChanged, cx| {
            this.query = filter.read(cx).query().to_string();
            this.refresh_matches();
            cx.notify();
        });
        let mut view = Self {
            playlist,
            is_user_playlist,
            tracks: Vec::new(),
            filter,
            query: String::new(),
            matches: Vec::new(),
            sort: None,
            sort_menu: SortMenu::default(),
            server_indices: Vec::new(),
            etag: None,
            is_loading: true,
            is_from_store: false,
            sync_count: library.read(cx).sync_count(),
            queued_offset: 0,
            error: None,
            recommendations: Recommendations::default(),
            player,
            smooth_scroll: SmoothScroll::new(scroll_handle.base_handle()),
            scroll_handle,
            header_size: MeasuredSize::default(),
            scroll_anchor: ScrollAnchor::default(),
            focus: TrackFocus::default(),
            _load_task: None,
            _summary_task: None,
            _sort_task: None,
            _recommendations_task: None,
            _player_observation: player_observation,
            _library_observation: library_observation,
            _downloads_observation: cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
            _library_subscriptions: library_subscriptions,
            _filter_subscription: filter_subscription,
        };
        view.restore_sort(cx);
        cx.on_release(|this, cx| this.feed_queue_after_release(cx))
            .detach();
        view
    }

    pub fn with_track_focus(mut self, track_id: Option<u64>) -> Self {
        self.focus = TrackFocus::new(track_id);
        self
    }

    pub fn scroll_handle(&self) -> &ScrollHandle {
        self.scroll_handle.base_handle()
    }

    fn build_menu_target(&self, index: usize, track: &TidalTrack) -> TrackTarget {
        let item = self
            .server_indices
            .get(index)
            .map(|server_index| PlaylistItemRef {
                index: *server_index,
                track_id: track.id,
                etag: self.etag.clone(),
            });
        TrackTarget {
            track: track.clone(),
            playlist: item
                .filter(|_| self.is_user_playlist)
                .map(|item| PlaylistContext {
                    uuid: self.playlist.uuid.clone(),
                    item,
                }),
        }
    }

    fn refresh_matches(&mut self) {
        self.matches = if self.query.is_empty() {
            Vec::new()
        } else {
            (0..self.tracks.len())
                .filter(|position| is_match(&self.tracks[*position], &self.query))
                .collect()
        };
    }

    fn row_count(&self) -> usize {
        if self.query.is_empty() {
            self.tracks.len()
        } else {
            self.matches.len()
        }
    }

    fn resolve_position(&self, row: usize) -> usize {
        if self.query.is_empty() {
            row
        } else {
            self.matches.get(row).copied().unwrap_or(usize::MAX)
        }
    }

    fn play_first(&mut self, cx: &mut Context<Self>) {
        let downloads = Downloads::global(cx).read(cx);
        let first = self
            .tracks
            .iter()
            .position(|track| !is_video(track) && downloads.is_playable(track.id, cx));
        if let Some(index) = first {
            self.play_from(index, cx);
        }
    }

    fn play_shuffled(&mut self, cx: &mut Context<Self>) {
        let queue = self.tracks.clone();
        let source = PlaybackSource {
            kind: "playlist".into(),
            id: self.playlist.uuid.clone(),
            name: self.playlist.title.clone(),
        };
        self.player
            .update(cx, |player, cx| player.play_all(queue, source, true, cx));
    }

    fn play_from(&mut self, index: usize, cx: &mut Context<Self>) {
        let is_unplayable = self.tracks.get(index).is_none_or(|track| {
            let downloads = Downloads::global(cx).read(cx);
            is_video(track) || !downloads.is_playable(track.id, cx)
        });
        if is_unplayable {
            return;
        }
        let queue = self.tracks.clone();
        let source = PlaybackSource {
            kind: "playlist".into(),
            id: self.playlist.uuid.clone(),
            name: self.playlist.title.clone(),
        };
        self.player
            .update(cx, |player, cx| player.play_queue(queue, index, source, cx));
    }
}

#[cfg(test)]
mod recommended_tests;
#[cfg(test)]
mod sort_tests;
#[cfg(test)]
mod state_tests;
#[cfg(test)]
mod tests;
