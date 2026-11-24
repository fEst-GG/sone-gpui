mod favorite_lists;
mod library_list;
mod row;
#[cfg(test)]
mod tests;
mod view;

use gpui_kit::*;

use super::{AppView, LibraryFilter, ViewSelected};
use crate::backend::AppState;
use crate::collection::Library;
use crate::offline::Downloads;

pub struct Sidebar {
    current_view: AppView,
    is_collapsed: bool,
    active_filter: LibraryFilter,
    user_id: Option<u64>,
    scroll_handle: ScrollHandle,
    _library_observation: Subscription,
    _downloads_observation: Subscription,
}

impl EventEmitter<ViewSelected> for Sidebar {}

impl Sidebar {
    pub fn new(current_view: AppView, cx: &mut Context<Self>) -> Self {
        let library = Library::global(cx);
        Self {
            current_view,
            is_collapsed: false,
            active_filter: LibraryFilter::Playlists,
            user_id: AppState::global(cx).tidal_client.user_id(),
            scroll_handle: ScrollHandle::new(),
            _library_observation: cx.observe(&library, |_, _, cx| cx.notify()),
            _downloads_observation: cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
        }
    }

    pub fn set_user_id(&mut self, user_id: u64, cx: &mut Context<Self>) {
        self.user_id = Some(user_id);
        cx.notify();
    }

    pub fn set_current_view(&mut self, view: AppView, cx: &mut Context<Self>) {
        self.current_view = view;
        cx.notify();
    }

    fn navigate(&mut self, view: AppView, cx: &mut Context<Self>) {
        cx.emit(ViewSelected(view));
    }
}
