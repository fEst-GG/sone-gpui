mod banner;
mod blobs;
mod columns;
mod header;
mod sorting;
#[cfg(test)]
mod tests;
mod videos;
mod view;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::VirtualListScrollHandle;
use gpui_kit::*;
use sone_store::Favorite;
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};

use crate::collection::Library;
use crate::navigation::ViewSelected;
use crate::playback::{is_video, PlaybackSource, Player};
use banner::Banner;
use sorting::{is_match, SortColumn, TrackSort};

const SORT_PREFERENCE: &str = "track-sort-favorites";
const FILTER_DELAY: Duration = Duration::from_millis(300);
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
}

#[derive(Clone, Copy)]
struct TrackMatch {
    position: usize,
    number: usize,
}

#[derive(Default)]
struct FavoriteTracks {
    rows: Rc<Vec<Favorite>>,
    tracks: Vec<TidalTrack>,
    loved_positions: Vec<usize>,
    matches: Vec<TrackMatch>,
    is_parsed: bool,
    _parse_task: Option<Task<()>>,
}

pub struct FavoritesView {
    tab: FavoritesTab,
    tracks: FavoriteTracks,
    videos: FavoriteTracks,
    sort: TrackSort,
    query: String,
    filter: Entity<InputState>,
    banner: Entity<Banner>,
    player: Entity<Player>,
    scroll_handle: VirtualListScrollHandle,
    content_width: Rc<Cell<Pixels>>,
    _filter_task: Option<Task<()>>,
    _sort_task: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<ViewSelected> for FavoritesView {}

fn parse_rows(rows: &[Favorite], item_type: &str) -> Vec<TidalTrack> {
    rows.iter()
        .filter_map(|row| {
            let mut item = row.item.clone();
            let fields = item.as_object_mut()?;
            if fields.get("duration").is_none_or(|value| value.is_null()) {
                fields.insert("duration".into(), 0.into());
            }
            let mut track: TidalTrack = serde_json::from_value(item).ok()?;
            track.backfill_artist();
            track.date_added = Some(row.added_at.clone());
            track.item_type = Some(item_type.to_string());
            Some(track)
        })
        .collect()
}

impl FavoritesView {
    pub fn new(player: Entity<Player>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let library = Library::global(cx);
        let filter = cx
            .new(|cx| InputState::new(window, cx).placeholder("Filter on title, artist or album"));
        let subscriptions = [
            cx.observe(&library, |this, _, cx| {
                this.read_library(cx);
                this.update_matches(cx);
            }),
            cx.observe(&player, |_, _, cx| cx.notify()),
            cx.subscribe(&filter, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.schedule_filter(cx);
                }
                cx.notify();
            }),
        ];
        let mut view = Self {
            tab: FavoritesTab::Tracks,
            tracks: FavoriteTracks::default(),
            videos: FavoriteTracks::default(),
            sort: TrackSort::default(),
            query: String::new(),
            filter,
            banner: cx.new(|cx| Banner::new(window, cx)),
            player,
            scroll_handle: VirtualListScrollHandle::new(),
            content_width: Rc::default(),
            _filter_task: None,
            _sort_task: None,
            _subscriptions: subscriptions,
        };
        view.restore_sort(cx);
        view.read_library(cx);
        view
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
        let rows = library.favorites(kind);
        let collection = self.collection_mut(kind);
        let is_read = collection._parse_task.is_some() && Rc::ptr_eq(&collection.rows, &rows);
        if is_read {
            return;
        }
        collection.rows = rows.clone();
        let item_type = match kind {
            FavoriteKind::Video => "video",
            _ => "track",
        };
        let rows: Vec<Favorite> = rows.to_vec();
        let parse_result = cx
            .background_executor()
            .spawn(async move { parse_rows(&rows, item_type) });
        let task = cx.spawn(async move |this, cx| {
            let tracks = parse_result.await;
            this.update(cx, |this, cx| {
                let sort = match kind {
                    FavoriteKind::Video => TrackSort::default(),
                    _ => this.sort,
                };
                let collection = this.collection_mut(kind);
                collection.tracks = tracks;
                collection.is_parsed = true;
                sort.apply(&mut collection.tracks);
                this.update_matches(cx);
            })
            .ok();
        });
        self.collection_mut(kind)._parse_task = Some(task);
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
        cx.notify();
    }

    fn schedule_filter(&mut self, cx: &mut Context<Self>) {
        self._filter_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FILTER_DELAY).await;
            this.update(cx, |this, cx| {
                this.query = this.filter.read(cx).value().trim().to_lowercase();
                this.update_matches(cx);
            })
            .ok();
        }));
    }

    fn select_tab(&mut self, tab: FavoritesTab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }

    fn sort_by(&mut self, column: SortColumn, cx: &mut Context<Self>) {
        self.set_sort(self.sort.toggle(column), cx);
        let value = self.sort.to_value();
        let collection = Library::global(cx).read(cx).collection().clone();
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = collection.store().set_preference(SORT_PREFERENCE, &value) {
                    log::warn!("[favorites] {e}");
                }
            })
            .detach();
    }

    fn set_sort(&mut self, sort: TrackSort, cx: &mut Context<Self>) {
        self.sort = sort;
        sort.apply(&mut self.tracks.tracks);
        self.update_matches(cx);
    }

    fn restore_sort(&mut self, cx: &mut Context<Self>) {
        let collection = Library::global(cx).read(cx).collection().clone();
        let read_task = cx
            .background_executor()
            .spawn(async move { collection.store().preference(SORT_PREFERENCE) });
        self._sort_task = Some(cx.spawn(async move |this, cx| {
            let result = read_task.await;
            this.update(cx, |this, cx| match result {
                Ok(value) => {
                    if let Some(sort) = value.as_ref().and_then(TrackSort::from_value) {
                        this.set_sort(sort, cx);
                    }
                }
                Err(e) => log::warn!("[favorites] {e}"),
            })
            .ok();
        }));
    }

    fn play_all(&mut self, cx: &mut Context<Self>) {
        let first_id = self
            .tracks
            .loved_positions
            .first()
            .map(|position| self.tracks.tracks[*position].id);
        if let Some(track_id) = first_id {
            self.play_track(track_id, cx);
        }
    }

    fn play_track(&mut self, track_id: u64, cx: &mut Context<Self>) {
        let queue: Vec<TidalTrack> = self
            .tracks
            .loved_positions
            .iter()
            .map(|position| self.tracks.tracks[*position].clone())
            .collect();
        let index = queue
            .iter()
            .position(|track| track.id == track_id && !is_video(track));
        let Some(index) = index else {
            return;
        };
        let source = PlaybackSource {
            id: TRACKS_SOURCE_ID.into(),
            name: "Loved Tracks".into(),
        };
        self.player
            .update(cx, |player, cx| player.play_queue(queue, index, source, cx));
    }
}
