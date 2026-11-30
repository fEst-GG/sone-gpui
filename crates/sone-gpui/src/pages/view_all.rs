use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::item_grid::{render_grid_skeleton, ItemGrid, SKELETON_COUNT};
use super::json::{unwrap_item, JsonExt};
use super::load_error::render_load_error;
use super::loading::{request, LoadState, PageError};
use super::measure::MeasuredWidth;
use super::page::{render_page_container, render_page_root, render_titled_page};
use super::{api, PageScroll};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::empty_state::EmptyState;
use crate::navigation::ViewSelected;
use crate::playback::Player;

const PAGE_SIZE: u32 = 50;
const LOAD_MORE_DISTANCE: f32 = 200.;

pub struct ViewAllView {
    title: String,
    api_path: String,
    artist_id: Option<u64>,
    state: LoadState<()>,
    grid: Entity<ItemGrid>,
    has_more: bool,
    next_offset: u32,
    is_loading_more: bool,
    scroll: PageScroll,
    width: MeasuredWidth,
    _tasks: Vec<Task<()>>,
    _subscription: Subscription,
}

impl EventEmitter<ViewSelected> for ViewAllView {}

pub fn parse_artist_page_items(raw: &Value) -> Vec<Value> {
    raw.list("items").iter().map(unwrap_item).collect()
}

pub fn collect_section_items(page: &Value) -> Vec<Value> {
    page.list("sections")
        .iter()
        .flat_map(|section| match section.get("items") {
            Some(Value::Array(items)) => items.clone(),
            _ => Vec::new(),
        })
        .collect()
}

impl ViewAllView {
    pub fn new(
        title: String,
        api_path: String,
        artist_id: Option<u64>,
        player: Entity<Player>,
        scroll: PageScroll,
        cx: &mut Context<Self>,
    ) -> Self {
        let grid = cx.new(|_| {
            ItemGrid::new("view-all", title.clone(), Vec::new(), artist_id, player)
                .hide_play_on_uniform_lists()
        });
        let subscription = cx.subscribe(&grid, |_, _, event: &ViewSelected, cx| {
            cx.emit(ViewSelected(event.0.clone()))
        });
        let mut view = Self {
            title,
            api_path,
            artist_id,
            state: LoadState::Loading,
            grid,
            has_more: false,
            next_offset: 0,
            is_loading_more: false,
            scroll,
            width: MeasuredWidth::default(),
            _tasks: Vec::new(),
            _subscription: subscription,
        };
        view.load_first(cx);
        view
    }

    fn fetch(&mut self, offset: u32, cx: &mut Context<Self>) -> Task<()> {
        let api_path = self.api_path.clone();
        match self.artist_id {
            Some(artist_id) => request(
                cx,
                move |client| {
                    api::fetch_artist_view_all(client, artist_id, api_path, offset, PAGE_SIZE)
                },
                move |this, result, cx| this.apply_page(offset, result, cx),
            ),
            None => request(
                cx,
                move |client| api::fetch_page(client, api_path),
                move |this, result, cx| this.apply_page(offset, result, cx),
            ),
        }
    }

    fn load_first(&mut self, cx: &mut Context<Self>) {
        let task = self.fetch(0, cx);
        self._tasks.push(task);
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self.load_first(cx);
        cx.notify();
    }

    fn apply_page(
        &mut self,
        offset: u32,
        result: Result<Value, PageError>,
        cx: &mut Context<Self>,
    ) {
        self.is_loading_more = false;
        self.grid
            .update(cx, |grid, cx| grid.set_loading_more(false, cx));
        match result {
            Ok(raw) => {
                let items = if self.artist_id.is_some() {
                    parse_artist_page_items(&raw)
                } else {
                    collect_section_items(&raw)
                };
                self.next_offset += items.len() as u32;
                self.has_more = self.artist_id.is_some() && items.len() as u32 >= PAGE_SIZE;
                self.grid.update(cx, |grid, cx| grid.extend(items, cx));
                self.state = LoadState::Ready(());
            }
            Err(error) if offset == 0 => {
                log::warn!(
                    "[view-all] {} failed to load: {}",
                    self.title,
                    error.message
                );
                self.state = LoadState::Failed(error);
            }
            Err(error) => {
                self.has_more = false;
                log::warn!("[view-all] more items failed: {}", error.message)
            }
        }
        cx.notify();
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.is_loading_more || !self.has_more || self.artist_id.is_none() {
            return;
        }
        self.is_loading_more = true;
        let offset = self.next_offset;
        self.grid
            .update(cx, |grid, cx| grid.set_loading_more(true, cx));
        let task = self.fetch(offset, cx);
        self._tasks.push(task);
    }
}

impl Render for ViewAllView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        if self.has_more && self.scroll.is_near_bottom(LOAD_MORE_DISTANCE) {
            cx.defer_in(window, |this, _, cx| this.load_more(cx));
        }
        let width = self.width.get().unwrap_or(1000.);
        let is_empty = self.grid.read(cx).len() == 0;
        let is_failed = matches!(self.state, LoadState::Failed(_));
        let body = match &self.state {
            LoadState::Loading => {
                render_grid_skeleton(width, SKELETON_COUNT, &theme).into_any_element()
            }
            LoadState::Failed(error) => render_load_error(
                "Couldn't load this page",
                &error.message,
                "retry",
                None,
                cx,
                |this, cx| this.retry(cx),
            )
            .fill()
            .into_any_element(),
            LoadState::Ready(()) if is_empty => {
                EmptyState::new("No items found").into_any_element()
            }
            LoadState::Ready(()) => self.grid.clone().into_any_element(),
        };
        render_titled_page(
            render_page_root(&theme),
            render_page_container().px_6().py_8(),
            div()
                .mb_8()
                .font_weight(TypeRole::HeadlineLarge.emphasized_weight())
                .text_color(theme.text_primary)
                .child(render_tracked_text(&self.title, 32., -0.025)),
            div()
                .relative()
                .w_full()
                .when(is_failed, |this| this.h_full())
                .child(self.width.probe())
                .child(body),
            is_failed,
        )
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{collect_section_items, parse_artist_page_items};
    use crate::pages::item::{self, ItemAction, ItemKind};

    #[test]
    fn artist_pages_unwrap_the_data_of_each_row() {
        let raw = json!({ "items": [{ "data": { "id": 1 } }, { "id": 2 }] });
        assert_eq!(
            parse_artist_page_items(&raw),
            vec![json!({ "id": 1 }), json!({ "id": 2 })]
        );
    }

    #[test]
    fn video_rows_stay_videos_whatever_their_own_type_says() {
        let raw = json!({ "items": [
            { "type": "VIDEO", "data": { "id": 537154263, "title": "The Dark Forest (Visualiser Video)",
              "type": "Other", "duration": 316, "image": "ddb5ed6d-d21e-464d-9cf3-677a102d6082",
              "artists": [{ "id": 16335, "name": "Muse" }], "album": { "id": 1, "cover": "c" } } },
            { "type": "VIDEO", "data": { "id": 245090954, "title": "Euphoria (Performance Video)",
              "type": "Live", "duration": 230, "image": "91704a96-c546-4d91-9560-05665d8bdc8e",
              "artists": [{ "id": 16335, "name": "Muse" }], "album": { "id": 1, "cover": "c" } } },
        ]});
        for video in parse_artist_page_items(&raw) {
            assert_eq!(item::kind(&video, None), ItemKind::Video);
            assert!(matches!(
                item::resolve_action(&video, None),
                ItemAction::PlayVideo
            ));
        }
    }

    #[test]
    fn section_pages_flatten_every_sections_items() {
        let page = json!({ "sections": [
            { "items": [{ "id": 1 }] },
            { "items": "not a list" },
            { "items": [{ "id": 2 }, { "id": 3 }] }
        ]});
        assert_eq!(collect_section_items(&page).len(), 3);
    }
}
