use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;
use serde_json::Value;

use super::api;
use super::item_grid::{render_grid_skeleton, ItemGrid};
use super::json::JsonExt;
use super::loading::{request, CurrentUser, LoadState, PageError};
use super::page::{page_container, page_root, render_empty, render_error};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::navigation::{LibraryFilter, PlaylistFolder, ViewSelected};
use crate::playback::Player;

const PAGE_SIZE: u32 = 50;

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

pub use self::items::{matches_filter, parse_folder_page_items};

pub struct LibraryAllView {
    filter: LibraryFilter,
    folder: Option<PlaylistFolder>,
    state: LoadState<()>,
    items: Vec<Value>,
    is_complete: bool,
    query: String,
    input: Option<Entity<InputState>>,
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
        });
        let subscription = cx.subscribe(&grid, |_, _, event: &ViewSelected, cx| {
            cx.emit(ViewSelected(event.0.clone()))
        });
        let mut view = Self {
            filter,
            folder,
            state: LoadState::Loading,
            items: Vec::new(),
            is_complete: false,
            query: String::new(),
            input: None,
            grid,
            player,
            _task: None,
            _subscriptions: vec![subscription],
        };
        view.fetch(0, String::new(), cx);
        view
    }

    fn fetch(&mut self, offset: u32, cursor: String, cx: &mut Context<Self>) {
        let filter = self.filter;
        let folder_id = self
            .folder
            .as_ref()
            .map_or_else(|| "root".to_string(), |folder| folder.id.clone());
        let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
        self._task = Some(request(
            cx,
            move |client| async move {
                if filter == LibraryFilter::Playlists {
                    return api::fetch_folder_page(client, folder_id, offset, PAGE_SIZE, cursor)
                        .await;
                }
                let user_id = match user_id {
                    Some(user_id) => user_id,
                    None => api::session_user_id(client.clone())
                        .await
                        .ok_or_else(|| PageError::from("Not signed in".to_string()))?,
                };
                api::fetch_favorites_page(client, filter, user_id, offset, PAGE_SIZE).await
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
                self.is_complete = true;
            }
            Ok(body) => {
                let (page, next_cursor) = if self.filter == LibraryFilter::Playlists {
                    parse_folder_page_items(&body)
                } else {
                    (body.list("items").to_vec(), None)
                };
                let total = body.count("totalNumberOfItems").unwrap_or(0) as usize;
                let fetched = page.len();
                self.items.extend(page);
                self.state = LoadState::Ready(());
                self.refresh_grid(cx);
                let has_more = match (self.filter, &next_cursor) {
                    (LibraryFilter::Playlists, Some(_)) => fetched > 0,
                    (LibraryFilter::Playlists, None) => false,
                    _ => fetched > 0 && self.items.len() < total,
                };
                if has_more {
                    let offset = self.items.len() as u32;
                    self.fetch(offset, next_cursor.unwrap_or_default(), cx);
                } else {
                    self.is_complete = true;
                }
            }
        }
        cx.notify();
    }

    fn refresh_grid(&mut self, cx: &mut Context<Self>) {
        let filtered: Vec<Value> = self
            .items
            .iter()
            .filter(|item| matches_filter(self.filter, item, &self.query))
            .cloned()
            .collect();
        let player = self.player.clone();
        let title = resolve_view_labels(self.filter).0;
        self.grid.update(cx, |grid, cx| {
            *grid = ItemGrid::new("library-all", title, filtered, None, player);
            cx.notify();
        });
    }

    fn ensure_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(input) = &self.input {
            return input.clone();
        }
        let placeholder = resolve_view_labels(self.filter).1;
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        self._subscriptions
            .push(cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.query = input.read(cx).value().to_string();
                    this.refresh_grid(cx);
                    cx.notify();
                }
            }));
        self.input = Some(input.clone());
        input
    }
}

impl Render for LibraryAllView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let input = self.ensure_input(window, cx);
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
            LoadState::Loading => render_grid_skeleton(1000., &theme).into_any_element(),
            LoadState::Failed(error) => {
                render_error(&theme, "Failed to load content", &error.message).into_any_element()
            }
            LoadState::Ready(()) if visible == 0 => render_empty(
                &theme,
                &if self.query.trim().is_empty() {
                    format!("No {plural} yet")
                } else {
                    format!("No {plural} match your search")
                },
            )
            .into_any_element(),
            LoadState::Ready(()) => self.grid.clone().into_any_element(),
        };
        page_root(&theme).child(
            page_container()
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
                                .text_size(px(14.))
                                .text_color(theme.text_muted)
                                .child(format!("{} {noun}", self.items.len())),
                        ),
                )
                .child(
                    div().px_8().pb_6().child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px(px(14.))
                            .py_2()
                            .rounded_md()
                            .bg(theme.bg_surface_hover.alpha(0.6))
                            .child(
                                svg()
                                    .path("icons/search.svg")
                                    .size(px(16.))
                                    .flex_shrink_0()
                                    .text_color(theme.text_disabled),
                            )
                            .child(
                                div().flex_1().text_size(px(13.)).child(
                                    Input::new(&input)
                                        .appearance(false)
                                        .bordered(false)
                                        .focus_bordered(false),
                                ),
                            ),
                    ),
                )
                .child(div().px_8().pb_8().child(body)),
        )
    }
}
