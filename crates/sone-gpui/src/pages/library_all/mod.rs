use std::time::Duration;

use gpui_kit::*;
use serde_json::Value;
use tidal_client::tidal_api::find_next_offset;

use super::api;
use super::item_grid::ItemGrid;
use super::json::JsonExt;
use super::loading::{request, CurrentUser, LoadState, PageError};
use super::measure::MeasuredSize;
use super::PageScroll;
use crate::library::filter_input::{FilterChanged, FilterInput};
use crate::navigation::{
    LibraryFilter, LibrarySort, PlaylistFolder, SortChanged, SortDropdown, ViewSelected,
};
use crate::playback::Player;

const PAGE_SIZE: u32 = 50;
const RETRY_DELAY: Duration = Duration::from_secs(2);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);

fn resolve_view_labels(
    filter: LibraryFilter,
) -> (&'static str, &'static str, &'static str, &'static str) {
    match filter {
        LibraryFilter::Playlists => (
            "Playlists",
            "Filter by title or creator",
            "playlist",
            "playlists",
        ),
        LibraryFilter::Albums => (
            "Your favorite albums",
            "Filter by title or artist",
            "album",
            "albums",
        ),
        LibraryFilter::Artists => ("Artists you follow", "Filter by name", "artist", "artists"),
        LibraryFilter::Mixes => (
            "Mixes & Radios you liked",
            "Filter by title",
            "mix",
            "mixes",
        ),
    }
}

mod items;
mod skeleton;
mod sticky_header;

use self::items::FolderPageItems;
pub use self::items::{matches_filter, parse_folder_page_items, read_entry};

pub struct LibraryAllView {
    filter: LibraryFilter,
    folder: Option<PlaylistFolder>,
    state: LoadState<()>,
    items: Vec<Value>,
    is_complete: bool,
    requested_cursor: String,
    retry_count: u32,
    query: String,
    filter_input: Entity<FilterInput>,
    sort_dropdown: Entity<SortDropdown>,
    sort: LibrarySort,
    grid: Entity<ItemGrid>,
    player: Entity<Player>,
    scroll: PageScroll,
    header_size: MeasuredSize,
    sort_size: MeasuredSize,
    _task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ViewSelected> for LibraryAllView {}

impl LibraryAllView {
    pub fn new(
        filter: LibraryFilter,
        folder: Option<PlaylistFolder>,
        player: Entity<Player>,
        scroll: PageScroll,
        cx: &mut Context<Self>,
    ) -> Self {
        let grid = cx.new(|_| {
            ItemGrid::new(
                "library-all",
                resolve_view_labels(filter).0,
                Vec::new(),
                None,
                player.clone(),
            )
            .with_more_buttons()
            .with_drops()
        });
        let subscription = cx.subscribe(&grid, |_, _, event: &ViewSelected, cx| {
            cx.emit(ViewSelected(event.0.clone()))
        });
        let placeholder = resolve_view_labels(filter).1;
        let filter_input = cx.new(|_| FilterInput::new(placeholder));
        let sort_dropdown = cx.new(|cx| SortDropdown::new(filter, cx));
        let filter_subscription =
            cx.subscribe(&filter_input, |this, input, _: &FilterChanged, cx| {
                this.query = input.read(cx).query().to_string();
                this.refresh_grid(cx);
                cx.notify();
            });
        let sort_subscription = cx.subscribe(&sort_dropdown, |this, _, event: &SortChanged, cx| {
            this.change_sort(event.0, cx);
        });
        Self {
            filter,
            folder,
            state: LoadState::Loading,
            items: Vec::new(),
            is_complete: false,
            requested_cursor: String::new(),
            retry_count: 0,
            query: String::new(),
            filter_input,
            sort_dropdown,
            sort: LibrarySort::default_for(filter),
            grid,
            player,
            scroll,
            header_size: MeasuredSize::default(),
            sort_size: MeasuredSize::default(),
            _task: None,
            _subscriptions: vec![subscription, filter_subscription, sort_subscription],
        }
    }

    fn change_sort(&mut self, sort: LibrarySort, cx: &mut Context<Self>) {
        let is_first_load = matches!(self.state, LoadState::Loading) && self.items.is_empty();
        if !is_first_load && sort == self.sort {
            return;
        }
        self.sort = sort;
        self.items.clear();
        self.is_complete = false;
        self.state = LoadState::Loading;
        self.refresh_grid(cx);
        self.fetch(0, String::new(), cx);
        cx.notify();
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self.fetch(0, String::new(), cx);
        cx.notify();
    }

    fn fetch(&mut self, offset: u32, cursor: String, cx: &mut Context<Self>) {
        self.requested_cursor = cursor.clone();
        let filter = self.filter;
        let sort = self.sort;
        let folder_id = self
            .folder
            .as_ref()
            .map_or_else(|| "root".to_string(), |folder| folder.id.clone());
        let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
        self._task = Some(request(
            cx,
            move |client| async move {
                if filter == LibraryFilter::Playlists {
                    return api::fetch_folder_page(
                        client, folder_id, offset, PAGE_SIZE, cursor, sort,
                    )
                    .await;
                }
                let user_id = match user_id {
                    Some(user_id) => user_id,
                    None => api::fetch_session_user_id(client.clone())
                        .await
                        .ok_or_else(|| PageError::from("Not signed in".to_string()))?,
                };
                api::fetch_favorites_page(client, filter, user_id, offset, PAGE_SIZE, sort).await
            },
            move |this, result, cx| this.apply(offset, result, cx),
        ));
    }

    fn apply(&mut self, offset: u32, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        match result {
            Err(error) if offset == 0 => {
                log::warn!(
                    "[library] {:?} failed to load: {}",
                    self.filter,
                    error.message
                );
                self.state = LoadState::Failed(error);
            }
            Err(error) => {
                log::warn!("[library] more items failed: {}", error.message);
                let is_transient = error
                    .status
                    .is_none_or(|status| status == 429 || status >= 500);
                if is_transient {
                    self.retry_later(offset, cx);
                } else {
                    self.is_complete = true;
                }
            }
            Ok(body) => {
                let FolderPageItems {
                    items: page,
                    cursor: next_cursor,
                    entry_count,
                } = if self.filter == LibraryFilter::Playlists {
                    parse_folder_page_items(&body)
                } else {
                    let items = body.list("items").to_vec();
                    FolderPageItems {
                        entry_count: items.len(),
                        items,
                        cursor: None,
                    }
                };
                let total = body.count("totalNumberOfItems").unwrap_or(0) as u32;
                self.retry_count = 0;
                self.items.extend(page);
                self.state = LoadState::Ready(());
                self.refresh_grid(cx);
                let next_page = match (self.filter, next_cursor) {
                    (LibraryFilter::Playlists, Some(cursor)) => (entry_count > 0
                        && cursor != self.requested_cursor)
                        .then_some((offset + entry_count as u32, cursor)),
                    (LibraryFilter::Playlists, None) => None,
                    _ => find_next_offset(offset, PAGE_SIZE, total)
                        .map(|next_offset| (next_offset, String::new())),
                };
                match next_page {
                    Some((next_offset, cursor)) => self.fetch(next_offset, cursor, cx),
                    None => self.is_complete = true,
                }
            }
        }
        cx.notify();
    }

    fn retry_later(&mut self, offset: u32, cx: &mut Context<Self>) {
        let delay = (RETRY_DELAY * 2u32.pow(self.retry_count.min(4))).min(MAX_RETRY_DELAY);
        self.retry_count += 1;
        let cursor = self.requested_cursor.clone();
        self._task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |this, cx| this.fetch(offset, cursor, cx))
                .ok();
        }));
    }

    fn refresh_grid(&mut self, cx: &mut Context<Self>) {
        let visible_items: Vec<Value> = self
            .items
            .iter()
            .filter(|item| matches_filter(self.filter, item, &self.query))
            .cloned()
            .collect();
        let player = self.player.clone();
        let title = resolve_view_labels(self.filter).0;
        self.grid.update(cx, |grid, cx| {
            *grid = ItemGrid::new("library-all", title, visible_items, None, player)
                .with_more_buttons()
                .with_drops();
            cx.notify();
        });
    }
}

mod view;

#[cfg(test)]
mod tests;
