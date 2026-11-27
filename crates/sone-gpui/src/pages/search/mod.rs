mod hits;
mod sticky_header;
mod view;

use gpui_kit::*;
use serde_json::Value;
use tidal_client::tidal_api::TidalTrack;

use super::item_grid::{GridColumns, ItemGrid};
use super::json::JsonExt;
use super::loading::{request, LoadState, PageError};
use super::measure::MeasuredSize;
use super::play::{parse_tracks, play_tracks};
use super::{api, PageScroll};
use crate::header::suggestions::{read_hit, DirectHit};
use crate::navigation::{AppView, SearchTab, ViewReplaced, ViewSelected};
use crate::playback::{PlaybackSource, Player};

const RESULT_LIMIT: u32 = 50;
const TAB_ORDER: [(SearchTab, &str); 7] = [
    (SearchTab::All, "All Results"),
    (SearchTab::TopHits, "Top Hits"),
    (SearchTab::Tracks, "Tracks"),
    (SearchTab::Videos, "Videos"),
    (SearchTab::Playlists, "Playlists"),
    (SearchTab::Albums, "Albums"),
    (SearchTab::Artists, "Artists"),
];
const PREVIEW_TRACKS: usize = 8;
const PREVIEW_VIDEOS: usize = 4;
const PREVIEW_CARDS: usize = 6;

pub(super) struct SearchResults {
    pub tracks: Vec<TidalTrack>,
    pub top_hits: Vec<DirectHit>,
    pub has_results: bool,
    pub grids: ResultGrids,
}

pub(super) struct ResultGrids {
    pub videos_preview: Entity<ItemGrid>,
    pub videos: Entity<ItemGrid>,
    pub playlists_preview: Entity<ItemGrid>,
    pub playlists: Entity<ItemGrid>,
    pub albums_preview: Entity<ItemGrid>,
    pub albums: Entity<ItemGrid>,
    pub artists_preview: Entity<ItemGrid>,
    pub artists: Entity<ItemGrid>,
    pub counts: [usize; 4],
}

pub struct SearchView {
    query: String,
    tab: SearchTab,
    player: Entity<Player>,
    state: LoadState<SearchResults>,
    scroll: PageScroll,
    header_size: MeasuredSize,
    tracks_size: MeasuredSize,
    _task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ViewSelected> for SearchView {}
impl EventEmitter<ViewReplaced> for SearchView {}

pub fn has_any_results(results: &Value) -> bool {
    ["tracks", "albums", "artists", "playlists", "videos"]
        .iter()
        .any(|key| !results.list(key).is_empty())
}

impl SearchView {
    pub fn new(
        query: String,
        tab: Option<SearchTab>,
        player: Entity<Player>,
        scroll: PageScroll,
        cx: &mut Context<Self>,
    ) -> Self {
        let trimmed_query = query.trim().to_string();
        let task = (!trimmed_query.is_empty()).then(|| Self::request_results(trimmed_query, cx));
        Self {
            query,
            tab: tab.unwrap_or(SearchTab::All),
            player,
            state: LoadState::Loading,
            scroll,
            header_size: MeasuredSize::default(),
            tracks_size: MeasuredSize::default(),
            _task: task,
            _subscriptions: Vec::new(),
        }
    }

    fn request_results(query: String, cx: &mut Context<Self>) -> Task<()> {
        request(
            cx,
            move |client| api::fetch_search_results(client, query, RESULT_LIMIT),
            |this, result, cx| this.apply(result, cx),
        )
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self._task = Some(Self::request_results(self.query.trim().to_string(), cx));
        cx.notify();
    }

    fn grid(
        &mut self,
        id: &'static str,
        items: Vec<Value>,
        max_columns: usize,
        cx: &mut Context<Self>,
    ) -> Entity<ItemGrid> {
        let player = self.player.clone();
        let title = format!("Search: {}", self.query);
        let grid = cx.new(|_| {
            ItemGrid::new(id, title, items, None, player)
                .with_columns(GridColumns::Viewport { max_columns })
        });
        self._subscriptions
            .push(cx.subscribe(&grid, |_, _, event: &ViewSelected, cx| {
                cx.emit(ViewSelected(event.0.clone()))
            }));
        grid
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.state = match result {
            Err(error) => {
                log::warn!("[search] {:?} failed: {}", self.query, error.message);
                LoadState::Failed(error)
            }
            Ok(results) => {
                let take = |key: &str, count: usize| -> Vec<Value> {
                    results.list(key).iter().take(count).cloned().collect()
                };
                let all = |key: &str| take(key, usize::MAX);
                let counts = [
                    results.list("videos").len(),
                    results.list("playlists").len(),
                    results.list("albums").len(),
                    results.list("artists").len(),
                ];
                let grids = ResultGrids {
                    videos_preview: self.grid(
                        "search-videos-preview",
                        take("videos", PREVIEW_VIDEOS),
                        4,
                        cx,
                    ),
                    videos: self.grid("search-videos", all("videos"), 4, cx),
                    playlists_preview: self.grid(
                        "search-playlists-preview",
                        take("playlists", PREVIEW_CARDS),
                        6,
                        cx,
                    ),
                    playlists: self.grid("search-playlists", all("playlists"), 6, cx),
                    albums_preview: self.grid(
                        "search-albums-preview",
                        take("albums", PREVIEW_CARDS),
                        6,
                        cx,
                    ),
                    albums: self.grid("search-albums", all("albums"), 6, cx),
                    artists_preview: self.grid(
                        "search-artists-preview",
                        take("artists", PREVIEW_CARDS),
                        6,
                        cx,
                    ),
                    artists: self.grid("search-artists", all("artists"), 6, cx),
                    counts,
                };
                LoadState::Ready(SearchResults {
                    tracks: parse_tracks(results.list("tracks")),
                    top_hits: results
                        .list("topHits")
                        .iter()
                        .filter_map(read_hit)
                        .collect(),
                    has_results: has_any_results(&results),
                    grids,
                })
            }
        };
        cx.notify();
    }

    pub fn set_tab(&mut self, tab: SearchTab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        cx.emit(ViewReplaced(AppView::Search {
            query: self.query.clone(),
            tab: Some(tab),
        }));
        cx.notify();
    }

    pub(super) fn play_track(&mut self, track_id: u64, cx: &mut Context<Self>) {
        let LoadState::Ready(results) = &self.state else {
            return;
        };
        let source = PlaybackSource {
            kind: "search".into(),
            id: self.query.clone(),
            name: format!("Search: {}", self.query),
        };
        play_tracks(
            &self.player,
            results.tracks.clone(),
            Some(track_id),
            source,
            cx,
        );
    }
}

#[cfg(test)]
mod tests;
