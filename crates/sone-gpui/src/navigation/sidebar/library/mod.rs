mod arrangement;
mod collect;
mod entry;
mod list;
mod picker;
mod query;
mod render;
mod row;
mod search;
#[cfg(test)]
mod tests;
mod view_mode;
#[cfg(test)]
mod view_tests;

use gpui_kit::component::input::InputState;
use gpui_kit::*;

use crate::collection::Library;
use crate::navigation::{AppView, ViewSelected};
use crate::offline::Downloads;
use crate::pages::measure::MeasuredWidth;
use crate::smooth_scroll::SmoothScroll;
use arrangement::ListSort;
use query::LibraryQuery;
use view_mode::ListView;

pub struct CollapseRequested;

pub struct LibraryPanel {
    current_view: AppView,
    user_id: Option<u64>,
    is_collapsed: bool,
    query: LibraryQuery,
    sort: ListSort,
    view: ListView,
    is_picker_open: bool,
    is_arrangement_chosen: bool,
    _restore_task: Option<Task<()>>,
    search_input: Option<Entity<InputState>>,
    is_search_open: bool,
    list_width: MeasuredWidth,
    scroll_handle: ScrollHandle,
    smooth_scroll: SmoothScroll,
    _library_observation: Subscription,
    _downloads_observation: Subscription,
    _search_subscription: Option<Subscription>,
}

impl EventEmitter<ViewSelected> for LibraryPanel {}
impl EventEmitter<CollapseRequested> for LibraryPanel {}

impl LibraryPanel {
    pub fn new(
        current_view: AppView,
        user_id: Option<u64>,
        is_collapsed: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let scroll_handle = ScrollHandle::new();
        let mut panel = Self {
            current_view,
            user_id,
            is_collapsed,
            query: LibraryQuery::default(),
            sort: ListSort::default(),
            view: ListView::default(),
            is_picker_open: false,
            is_arrangement_chosen: false,
            _restore_task: None,
            search_input: None,
            is_search_open: false,
            _search_subscription: None,
            list_width: MeasuredWidth::default(),
            smooth_scroll: SmoothScroll::new(&scroll_handle),
            scroll_handle,
            _library_observation: cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
            _downloads_observation: cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
        };
        panel.restore_arrangement(cx);
        panel
    }

    pub fn set_current_view(&mut self, view: AppView, cx: &mut Context<Self>) {
        self.current_view = view;
        cx.notify();
    }

    pub fn set_user_id(&mut self, user_id: u64, cx: &mut Context<Self>) {
        self.user_id = Some(user_id);
        cx.notify();
    }

    pub fn set_collapsed(&mut self, is_collapsed: bool, cx: &mut Context<Self>) {
        self.is_collapsed = is_collapsed;
        cx.notify();
    }

    fn change_query(&mut self, change: impl FnOnce(&mut LibraryQuery), cx: &mut Context<Self>) {
        change(&mut self.query);
        cx.notify();
    }
}
