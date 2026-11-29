mod arrangement;
mod collect;
#[cfg(test)]
mod drop_tests;
mod entry;
mod entry_row;
#[cfg(test)]
mod folder_tests;
mod header;
mod list;
mod listing;
#[cfg(test)]
mod loved_tests;
mod picker;
mod pin_drag;
#[cfg(test)]
mod pin_tests;
#[cfg(test)]
mod play_tests;
mod query;
mod render;
mod row;
mod search;
#[cfg(test)]
mod tests;
mod view_mode;
#[cfg(test)]
mod view_tests;
mod virtual_rows;
#[cfg(test)]
mod virtual_tests;

use gpui_kit::component::input::InputState;
use gpui_kit::component::VirtualListScrollHandle;
use gpui_kit::*;
use sone_store::{FolderItem, ROOT_FOLDER_ID};

use super::SidebarMode;
use crate::collection::Library;
use crate::navigation::{AppView, PlaylistFolder, ViewSelected};
use crate::offline::Downloads;
use crate::pages::measure::{MeasuredBounds, MeasuredWidth};
use crate::playback::Player;
use crate::smooth_scroll::SmoothScroll;
use arrangement::ListSort;
use query::LibraryQuery;
use view_mode::ListView;

pub enum SizeRequest {
    Collapse,
    Enlarge,
    Fullscreen,
}

pub struct LibraryPanel {
    current_view: AppView,
    user_id: Option<u64>,
    player: Entity<Player>,
    mode: SidebarMode,
    can_resize: bool,
    can_collapse: bool,
    is_compact: bool,
    query: LibraryQuery,
    folder_path: Vec<PlaylistFolder>,
    sort: ListSort,
    view: ListView,
    is_picker_open: bool,
    picker_bounds: MeasuredBounds,
    is_arrangement_chosen: bool,
    _restore_task: Option<Task<()>>,
    search_input: Option<Entity<InputState>>,
    is_search_open: bool,
    list_width: MeasuredWidth,
    scroll_handle: VirtualListScrollHandle,
    chips_scroll: ScrollHandle,
    revision: u64,
    listing: Option<listing::Listing>,
    #[cfg(test)]
    listing_build_count: usize,
    smooth_scroll: SmoothScroll,
    _library_observation: Subscription,
    _downloads_observation: Subscription,
    _search_subscription: Option<Subscription>,
}

impl EventEmitter<ViewSelected> for LibraryPanel {}
impl EventEmitter<SizeRequest> for LibraryPanel {}

impl LibraryPanel {
    pub fn new(
        current_view: AppView,
        user_id: Option<u64>,
        player: Entity<Player>,
        mode: SidebarMode,
        cx: &mut Context<Self>,
    ) -> Self {
        let scroll_handle = VirtualListScrollHandle::new();
        let mut panel = Self {
            current_view,
            user_id,
            player,
            mode,
            can_resize: true,
            can_collapse: true,
            is_compact: false,
            query: LibraryQuery::default(),
            folder_path: Vec::new(),
            sort: ListSort::default(),
            view: ListView::default(),
            is_picker_open: false,
            picker_bounds: MeasuredBounds::default(),
            is_arrangement_chosen: false,
            _restore_task: None,
            search_input: None,
            is_search_open: false,
            _search_subscription: None,
            list_width: MeasuredWidth::default(),
            smooth_scroll: SmoothScroll::new(scroll_handle.base_handle()),
            chips_scroll: ScrollHandle::new(),
            scroll_handle,
            revision: 0,
            listing: None,
            #[cfg(test)]
            listing_build_count: 0,
            _library_observation: cx.observe(&Library::global(cx), |this, _, cx| {
                this.revision += 1;
                cx.notify()
            }),
            _downloads_observation: cx.observe(&Downloads::global(cx), |this, _, cx| {
                this.revision += 1;
                cx.notify()
            }),
        };
        panel.restore_arrangement(cx);
        panel
    }

    pub fn set_current_view(&mut self, view: AppView, cx: &mut Context<Self>) {
        if let Some(key) = entry::view_key(&view) {
            Library::global(cx).update(cx, |library, cx| library.push_opened(&key, cx));
        }
        self.current_view = view;
        cx.notify();
    }

    pub fn set_user_id(&mut self, user_id: u64, cx: &mut Context<Self>) {
        self.user_id = Some(user_id);
        cx.notify();
    }

    pub fn set_resizable(&mut self, can_resize: bool, cx: &mut Context<Self>) {
        self.can_resize = can_resize;
        cx.notify();
    }

    pub fn set_collapsible(&mut self, can_collapse: bool, cx: &mut Context<Self>) {
        self.can_collapse = can_collapse;
        cx.notify();
    }

    pub fn set_compact(&mut self, is_compact: bool, cx: &mut Context<Self>) {
        if self.is_compact == is_compact {
            return;
        }
        self.is_compact = is_compact;
        cx.notify();
    }

    #[cfg(test)]
    pub fn is_compact(&self) -> bool {
        self.is_compact
    }

    pub fn set_mode(&mut self, mode: SidebarMode, list_width: f32, cx: &mut Context<Self>) {
        if self.mode != mode && list_width > 0. {
            self.list_width.set(list_width);
        }
        self.mode = mode;
        cx.notify();
    }

    #[cfg(test)]
    pub fn mode(&self) -> SidebarMode {
        self.mode
    }

    fn is_collapsed(&self) -> bool {
        self.mode == SidebarMode::Collapsed
    }

    fn change_query(&mut self, change: impl FnOnce(&mut LibraryQuery), cx: &mut Context<Self>) {
        change(&mut self.query);
        cx.notify();
    }

    fn current_folder(&self) -> Option<&PlaylistFolder> {
        self.folder_path.last().filter(|_| !self.is_collapsed())
    }

    fn open_folder(&mut self, folder: PlaylistFolder, cx: &mut Context<Self>) {
        self.folder_path.push(folder);
        self.scroll_handle
            .base_handle()
            .set_offset(point(px(0.), px(0.)));
        self.query.clear_chips();
        cx.notify();
    }

    fn leave_folder(&mut self, cx: &mut Context<Self>) {
        self.folder_path.pop();
        self.scroll_handle
            .base_handle()
            .set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    fn refresh_folder_path(&mut self, cx: &mut Context<Self>) {
        let library = Library::global(cx).read(cx);
        let mut parent_id = ROOT_FOLDER_ID.to_string();
        let mut refreshed = Vec::new();
        for folder in &self.folder_path {
            let entries = library.folder_entries(&parent_id);
            let found = entries.iter().find_map(|entry| match &entry.item {
                FolderItem::Folder(found) if found.id == folder.id => Some(found),
                _ => None,
            });
            let Some(found) = found else { break };
            refreshed.push(PlaylistFolder::from(found));
            parent_id = folder.id.clone();
        }
        self.folder_path = refreshed;
    }
}
