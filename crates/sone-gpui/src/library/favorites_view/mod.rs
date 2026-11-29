mod banner;
mod blobs;
mod columns;
mod empty;
mod header;
mod loved_tracks;
mod sort_preference;
mod sticky_header;
#[cfg(test)]
mod tests;
mod videos;
mod view;

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::VirtualListScrollHandle;
use gpui_kit::*;
use sone_store::{Favorite, StoreError};
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};
use tokio::sync::oneshot;

use crate::collection::Library;
use crate::library::filter_input::{is_match, FilterChanged, FilterInput};
use crate::library::sort_menu::SortMenu;
use crate::library::track_sort::TrackSort;
use crate::navigation::ViewSelected;
use crate::offline::Downloads;
use crate::pages::measure::MeasuredSize;
use crate::pages::track_focus::TrackFocus;
use crate::pages::ScrollAnchor;
use crate::playback::Player;
use crate::smooth_scroll::SmoothScroll;
use banner::Banner;
use loved_tracks::{find_first_playable_id, play_queue_at};
use view::LEADING_ITEM_COUNT;

pub use loved_tracks::{build_loved_source, play_loved_tracks, read_loved_tracks};

pub(super) const TRACKS_SOURCE_ID: &str = "favorites";
pub(super) const VIDEOS_SOURCE_ID: &str = "favorites-videos";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FavoritesTab {
    Tracks,
    Videos,
}

impl FavoritesTab {
    const ALL: [Self; 2] = [Self::Tracks, Self::Videos];

    fn label(self) -> &'static str {
        match self {
            Self::Tracks => "Tracks",
            Self::Videos => "Videos",
        }
    }

    fn kind(self) -> FavoriteKind {
        match self {
            Self::Tracks => FavoriteKind::Track,
            Self::Videos => FavoriteKind::Video,
        }
    }
}

#[derive(Clone, Copy)]
struct TrackMatch {
    position: usize,
    number: usize,
}

#[derive(Default)]
struct FavoriteTracks {
    revision: Option<usize>,
    tracks: Vec<TidalTrack>,
    loved_positions: Vec<usize>,
    matches: Vec<TrackMatch>,
    is_parsed: bool,
    is_read_failed: bool,
    _read_task: Option<Task<()>>,
}

pub struct FavoritesView {
    tab: FavoritesTab,
    tracks: FavoriteTracks,
    videos: FavoriteTracks,
    sort: TrackSort,
    sort_menu: SortMenu,
    query: String,
    filter: Entity<FilterInput>,
    banner: Entity<Banner>,
    player: Entity<Player>,
    scroll_handle: VirtualListScrollHandle,
    smooth_scroll: SmoothScroll,
    content_width: Rc<Cell<Pixels>>,
    header_size: MeasuredSize,
    scroll_anchor: ScrollAnchor,
    focus: TrackFocus,
    _sort_task: Option<Task<()>>,
    last_sort_save: Option<oneshot::Receiver<()>>,
    _subscriptions: [Subscription; 4],
}

impl EventEmitter<ViewSelected> for FavoritesView {}

fn parse_rows(rows: Vec<Favorite>, item_type: &str) -> Vec<TidalTrack> {
    rows.into_iter()
        .filter_map(|row| {
            let mut item = row.item;
            let fields = item.as_object_mut()?;
            if fields.get("duration").is_none_or(|value| value.is_null()) {
                fields.insert("duration".into(), 0.into());
            }
            let mut track: TidalTrack = serde_json::from_value(item).ok()?;
            track.backfill_artist();
            track.date_added = Some(row.added_at);
            track.item_type = Some(item_type.to_string());
            Some(track)
        })
        .collect()
}

impl FavoritesView {
    pub fn new(player: Entity<Player>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let library = Library::global(cx);
        let filter = cx.new(|_| FilterInput::new("Filter on title, artist or album"));
        let subscriptions = [
            cx.observe(&library, |this, _, cx| {
                this.read_library(cx);
                this.update_matches(cx);
            }),
            cx.observe(&player, |_, _, cx| cx.notify()),
            cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
            cx.subscribe(&filter, |this, filter, _: &FilterChanged, cx| {
                this.query = filter.read(cx).query().to_string();
                this.update_matches(cx);
            }),
        ];
        let scroll_handle = VirtualListScrollHandle::new();
        let mut view = Self {
            tab: FavoritesTab::Tracks,
            tracks: FavoriteTracks::default(),
            videos: FavoriteTracks::default(),
            sort: TrackSort::default(),
            sort_menu: SortMenu::default(),
            query: String::new(),
            filter,
            banner: cx.new(|cx| Banner::new(scroll_handle.clone(), window, cx)),
            player,
            smooth_scroll: SmoothScroll::new(scroll_handle.base_handle()),
            scroll_handle,
            content_width: Rc::default(),
            header_size: MeasuredSize::default(),
            scroll_anchor: ScrollAnchor::default(),
            focus: TrackFocus::default(),
            _sort_task: None,
            last_sort_save: None,
            _subscriptions: subscriptions,
        };
        view.restore_sort(cx);
        view.read_library(cx);
        view
    }

    pub fn with_track_focus(mut self, track_id: Option<u64>) -> Self {
        self.focus = TrackFocus::new(track_id);
        self
    }

    pub fn scroll_handle(&self) -> &ScrollHandle {
        self.scroll_handle.base_handle()
    }

    pub fn attach_window(&mut self, window: &Window, cx: &mut Context<Self>) {
        let scroll_handle = self.scroll_handle.clone();
        self.banner = cx.new(|cx| Banner::new(scroll_handle, window, cx));
        cx.notify();
    }

    fn read_library(&mut self, cx: &mut Context<Self>) {
        self.read_kind(FavoriteKind::Track, cx);
        self.read_kind(FavoriteKind::Video, cx);
    }

    fn collection_mut(&mut self, kind: FavoriteKind) -> &mut FavoriteTracks {
        match kind {
            FavoriteKind::Video => &mut self.videos,
            _ => &mut self.tracks,
        }
    }

    fn read_kind(&mut self, kind: FavoriteKind, cx: &mut Context<Self>) {
        let library = Library::global(cx).read(cx);
        if library.is_loading_favorites(kind) {
            return;
        }
        let revision = Some(library.favorites_revision(kind));
        let collection = library.collection().clone();
        let tab_tracks = self.collection_mut(kind);
        if tab_tracks.revision == revision {
            return;
        }
        tab_tracks.revision = revision;
        let item_type = match kind {
            FavoriteKind::Video => "video",
            _ => "track",
        };
        let read_task = cx.background_executor().spawn(async move {
            let rows = collection.store().favorites(kind)?;
            Ok::<_, StoreError>(parse_rows(rows, item_type))
        });
        let task = cx.spawn(async move |this, cx| {
            let read_result = read_task.await;
            this.update(cx, |this, cx| {
                let sort = match kind {
                    FavoriteKind::Video => TrackSort::default(),
                    _ => this.sort,
                };
                let tab_tracks = this.collection_mut(kind);
                tab_tracks.is_parsed = true;
                tab_tracks.is_read_failed = read_result.is_err();
                match read_result {
                    Ok(mut tracks) => {
                        sort.apply(&mut tracks);
                        tab_tracks.tracks = tracks;
                    }
                    Err(e) => log::warn!("[library] {e}"),
                }
                this.update_matches(cx);
            })
            .ok();
        });
        self.collection_mut(kind)._read_task = Some(task);
    }

    fn update_matches(&mut self, cx: &mut Context<Self>) {
        let library = Library::global(cx).read(cx);
        for kind in [FavoriteKind::Track, FavoriteKind::Video] {
            let query = self.query.clone();
            let collection = match kind {
                FavoriteKind::Video => &mut self.videos,
                _ => &mut self.tracks,
            };
            let tracks = &collection.tracks;
            collection.loved_positions = (0..tracks.len())
                .filter(|position| library.is_favorite(kind, &tracks[*position].id.to_string()))
                .collect();
            collection.matches = collection
                .loved_positions
                .iter()
                .enumerate()
                .filter(|(_, position)| query.is_empty() || is_match(&tracks[**position], &query))
                .map(|(number, position)| TrackMatch {
                    position: *position,
                    number,
                })
                .collect();
        }
        self.start_track_focus(cx);
        cx.notify();
    }

    fn start_track_focus(&mut self, cx: &mut Context<Self>) {
        let Some(track_id) = self.focus.requested_id() else {
            return;
        };
        let is_loading = Library::global(cx)
            .read(cx)
            .is_loading_favorites(FavoriteKind::Track);
        if is_loading || !self.tracks.is_parsed {
            return;
        }
        let row = self
            .tracks
            .matches
            .iter()
            .position(|track_match| self.tracks.tracks[track_match.position].id == track_id);
        let scroll = self.scroll_handle.base_handle();
        let top_inset = self.sticky_height(cx);
        if self.focus.start(row.is_some(), scroll, top_inset, cx) {
            let item = LEADING_ITEM_COUNT + row.unwrap_or_default();
            self.scroll_handle
                .scroll_to_item(item, ScrollStrategy::Center);
        }
    }

    fn select_tab(&mut self, tab: FavoritesTab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }

    fn loved_queue(&self) -> Vec<TidalTrack> {
        self.tracks
            .loved_positions
            .iter()
            .map(|position| self.tracks.tracks[*position].clone())
            .collect()
    }

    fn play_all(&mut self, cx: &mut Context<Self>) {
        if self.tab != FavoritesTab::Tracks {
            return;
        }
        let queue = self.loved_queue();
        if let Some(track_id) = find_first_playable_id(&queue, cx) {
            play_queue_at(&self.player, queue, track_id, cx);
        }
    }

    fn play_shuffled(&mut self, cx: &mut Context<Self>) {
        if self.tab != FavoritesTab::Tracks {
            return;
        }
        let queue = self.loved_queue();
        self.player.update(cx, |player, cx| {
            player.play_all(queue, build_loved_source(), true, cx)
        });
    }

    fn play_track(&mut self, track_id: u64, cx: &mut Context<Self>) {
        play_queue_at(&self.player, self.loved_queue(), track_id, cx);
    }
}
