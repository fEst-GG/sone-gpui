use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::api;
use super::item_grid::ItemGrid;
use super::json::JsonExt;
use super::load_error::render_load_error;
use super::loading::{request, CurrentUser, LoadState, PageError};
use super::page::{render_page_container, render_page_root};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::empty_state::EmptyState;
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

use self::items::FolderPageItems;
pub use self::items::{matches_filter, parse_folder_page_items};

pub struct LibraryAllView {
    filter: LibraryFilter,
    folder: Option<PlaylistFolder>,
    state: LoadState<()>,
    items: Vec<Value>,
    is_complete: bool,
    next_cursor: String,
    retry_count: u32,
    query: String,
    filter_input: Entity<FilterInput>,
    sort_dropdown: Entity<SortDropdown>,
    sort: LibrarySort,
    grid: Entity<ItemGrid>,
    player: Entity<Player>,
    _task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ViewSelected> for LibraryAllView {}

impl LibraryAllView {
    pub fn new(
        filter: LibraryFilter,
        folder: Option<PlaylistFolder>,
        player: Entity<Player>,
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
            next_cursor: String::new(),
            retry_count: 0,
            query: String::new(),
            filter_input,
            sort_dropdown,
            sort: LibrarySort::default_for(filter),
            grid,
            player,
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
                let total = body.count("totalNumberOfItems").unwrap_or(0) as usize;
                self.retry_count = 0;
                self.items.extend(page);
                self.state = LoadState::Ready(());
                self.refresh_grid(cx);
                let has_more = match (self.filter, &next_cursor) {
                    (LibraryFilter::Playlists, Some(_)) => entry_count > 0,
                    (LibraryFilter::Playlists, None) => false,
                    _ => entry_count > 0 && self.items.len() < total,
                };
                if has_more {
                    let offset = match self.filter {
                        LibraryFilter::Playlists => offset + entry_count as u32,
                        _ => self.items.len() as u32,
                    };
                    self.next_cursor = next_cursor.unwrap_or_default();
                    self.fetch(offset, self.next_cursor.clone(), cx);
                } else {
                    self.is_complete = true;
                }
            }
        }
        cx.notify();
    }

    fn retry_later(&mut self, offset: u32, cx: &mut Context<Self>) {
        let delay = (RETRY_DELAY * 2u32.pow(self.retry_count.min(4))).min(MAX_RETRY_DELAY);
        self.retry_count += 1;
        let cursor = self.next_cursor.clone();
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
                .with_more_buttons();
            cx.notify();
        });
    }
}

impl Render for LibraryAllView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let (title, _, singular, plural) = resolve_view_labels(self.filter);
        let heading = self
            .folder
            .as_ref()
            .map_or_else(|| title.to_string(), |folder| folder.name.clone());
        let visible = self.grid.read(cx).len();
        let noun = if self.items.len() == 1 {
            singular
        } else {
            plural
        };
        let body = match &self.state {
            LoadState::Loading => return skeleton::render_skeleton(&theme).into_any_element(),
            LoadState::Failed(error) => render_load_error(
                "Couldn't load your library",
                &error.message,
                "retry",
                None,
                &theme,
                cx,
                |this, cx| this.retry(cx),
            )
            .fill()
            .into_any_element(),
            LoadState::Ready(()) if visible == 0 => {
                EmptyState::new(if self.query.trim().is_empty() {
                    format!("No {plural} yet")
                } else {
                    format!("No {plural} match your search")
                })
                .into_any_element()
            }
            LoadState::Ready(()) => self.grid.clone().into_any_element(),
        };
        let is_failed = matches!(self.state, LoadState::Failed(_));
        render_page_root(&theme)
            .when(is_failed, |this| this.h_full().flex().flex_col())
            .child(
                render_page_container()
                    .when(is_failed, |this| this.flex_1().flex().flex_col())
                    .child(
                        div()
                            .px_8()
                            .pt_10()
                            .pb_6()
                            .child(
                                div()
                                    .line_height(px(40.))
                                    .font_weight(TypeRole::HeadlineLarge.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .child(render_tracked_text(&heading, 32., -0.025)),
                            )
                            .child(
                                div()
                                    .mt_1()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .text_size(px(14.))
                                            .text_color(theme.text_muted)
                                            .child(format!("{} {noun}", self.items.len())),
                                    )
                                    .child(self.sort_dropdown.clone()),
                            ),
                    )
                    .child(div().px_8().pb_6().child(self.filter_input.clone()))
                    .child(
                        div()
                            .px_8()
                            .pb_8()
                            .when(is_failed, |this| this.flex_1())
                            .child(body),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
