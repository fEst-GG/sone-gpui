mod collect;
mod entry;
mod list;
mod render;
mod row;
#[cfg(test)]
mod tests;

use gpui_kit::*;

use crate::collection::Library;
use crate::navigation::{AppView, LibraryFilter, ViewSelected};
use crate::smooth_scroll::SmoothScroll;

pub struct CollapseRequested;

pub struct LibraryPanel {
    current_view: AppView,
    user_id: Option<u64>,
    is_collapsed: bool,
    kind: Option<LibraryFilter>,
    scroll_handle: ScrollHandle,
    smooth_scroll: SmoothScroll,
    _library_observation: Subscription,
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
        Self {
            current_view,
            user_id,
            is_collapsed,
            kind: None,
            smooth_scroll: SmoothScroll::new(&scroll_handle),
            scroll_handle,
            _library_observation: cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
        }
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

    fn select_kind(&mut self, kind: Option<LibraryFilter>, cx: &mut Context<Self>) {
        self.kind = kind;
        cx.notify();
    }
}
