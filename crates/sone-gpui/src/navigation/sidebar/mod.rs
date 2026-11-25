mod favorite_lists;
mod library_list;
mod row;
#[cfg(test)]
mod tests;
mod view;

use std::time::Duration;

use gpui_kit::*;

use serde_json::json;

use super::{
    AppView, FeedUnseen, LibraryFilter, LibrarySort, SortChanged, SortDropdown, ViewSelected,
};
use crate::appearance::ease_in_out;
use crate::backend::AppState;
use crate::collection::Library;
use crate::now_playing::Transition;
use crate::offline::Downloads;
use crate::redraw::render_cached;
use crate::smooth_scroll::SmoothScroll;

pub struct Sidebar {
    current_view: AppView,
    is_collapsed: bool,
    width: Transition,
    feed_unseen: Entity<FeedUnseen>,
    _restore_task: Option<Task<()>>,
    active_filter: LibraryFilter,
    user_id: Option<u64>,
    scroll_handle: ScrollHandle,
    smooth_scroll: SmoothScroll,
    sort_dropdowns: Vec<Entity<SortDropdown>>,
    _library_observation: Subscription,
    _downloads_observation: Subscription,
    _feed_observation: Subscription,
    _sort_subscriptions: Vec<Subscription>,
}

const COLLAPSED_PREFERENCE: &str = "sidebar-collapsed";
const EXPANDED_WIDTH: f32 = 280.;
const COLLAPSED_WIDTH: f32 = 60.;
const WIDTH_DURATION: Duration = Duration::from_millis(300);

impl EventEmitter<ViewSelected> for Sidebar {}

fn resolve_width(is_collapsed: bool) -> f32 {
    match is_collapsed {
        true => COLLAPSED_WIDTH,
        false => EXPANDED_WIDTH,
    }
}

pub fn render_sidebar(sidebar: &Entity<Sidebar>, window: &Window, cx: &App) -> Div {
    let now = cx.background_executor().now();
    let width = sidebar.read(cx).width;
    if width.is_running(now) {
        window.request_animation_frame();
    }
    render_cached(sidebar.clone(), window)
        .w(px(width.value(now)))
        .h_full()
        .flex_shrink_0()
}

impl Sidebar {
    pub fn new(current_view: AppView, cx: &mut Context<Self>) -> Self {
        let library = Library::global(cx);
        let feed_unseen = FeedUnseen::global(cx);
        let sort_dropdowns: Vec<Entity<SortDropdown>> = LibraryFilter::ALL
            .into_iter()
            .map(|filter| cx.new(|cx| SortDropdown::new(filter, true, cx)))
            .collect();
        let sort_subscriptions = sort_dropdowns
            .iter()
            .map(|dropdown| cx.subscribe(dropdown, |_, _, _: &SortChanged, cx| cx.notify()))
            .collect();
        let scroll_handle = ScrollHandle::new();
        let mut sidebar = Self {
            current_view,
            is_collapsed: false,
            width: Transition::new(EXPANDED_WIDTH, WIDTH_DURATION, ease_in_out),
            feed_unseen: feed_unseen.clone(),
            _restore_task: None,
            active_filter: LibraryFilter::Playlists,
            user_id: AppState::global(cx).tidal_client.user_id(),
            smooth_scroll: SmoothScroll::new(&scroll_handle),
            scroll_handle,
            _library_observation: cx.observe(&library, |_, _, cx| cx.notify()),
            _downloads_observation: cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
            _feed_observation: cx.observe(&feed_unseen, |_, _, cx| cx.notify()),
            sort_dropdowns,
            _sort_subscriptions: sort_subscriptions,
        };
        sidebar.restore_collapsed(cx);
        sidebar
    }

    fn restore_collapsed(&mut self, cx: &mut Context<Self>) {
        let collection = Library::global(cx).read(cx).collection().clone();
        let read_task = cx
            .background_executor()
            .spawn(async move { collection.store().preference(COLLAPSED_PREFERENCE) });
        self._restore_task = Some(cx.spawn(async move |this, cx| {
            let result = read_task.await;
            this.update(cx, |this, cx| match result {
                Ok(value) => {
                    this.is_collapsed = value.and_then(|value| value.as_bool()).unwrap_or(false);
                    let width = resolve_width(this.is_collapsed);
                    this.width = Transition::new(width, WIDTH_DURATION, ease_in_out);
                    cx.notify();
                }
                Err(e) => log::warn!("[sidebar] {e}"),
            })
            .ok();
        }));
    }

    fn animate_width(&mut self, cx: &App) {
        let width = resolve_width(self.is_collapsed);
        match cx.reduce_motion() {
            true => self.width = Transition::new(width, WIDTH_DURATION, ease_in_out),
            false => self.width.retarget(width, cx.background_executor().now()),
        }
    }

    fn toggle_collapsed(&mut self, cx: &mut Context<Self>) {
        self.is_collapsed = !self.is_collapsed;
        self.animate_width(cx);
        let collection = Library::global(cx).read(cx).collection().clone();
        let is_collapsed = self.is_collapsed;
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = collection
                    .store()
                    .set_preference(COLLAPSED_PREFERENCE, &json!(is_collapsed))
                {
                    log::warn!("[sidebar] {e}");
                }
            })
            .detach();
        cx.notify();
    }

    pub fn set_user_id(&mut self, user_id: u64, cx: &mut Context<Self>) {
        self.user_id = Some(user_id);
        self.feed_unseen
            .update(cx, |feed_unseen, cx| feed_unseen.load(user_id, cx));
        cx.notify();
    }

    pub fn set_current_view(&mut self, view: AppView, cx: &mut Context<Self>) {
        self.current_view = view;
        cx.notify();
    }

    fn sort_of(&self, filter: LibraryFilter, cx: &App) -> LibrarySort {
        let index = LibraryFilter::ALL
            .iter()
            .position(|candidate| *candidate == filter)
            .unwrap_or_default();
        self.sort_dropdowns[index].read(cx).sort()
    }

    fn navigate(&mut self, view: AppView, cx: &mut Context<Self>) {
        cx.emit(ViewSelected(view));
    }
}
