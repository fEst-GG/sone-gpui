mod library_list;
#[cfg(test)]
mod tests;
mod view;

use gpui_kit::*;
use tidal_client::tidal_api::PlaylistFolderQuery;

use super::library_items::{parse_folder_page, LibraryItem};
use super::{AppView, LibraryFilter, ViewSelected};
use crate::backend::AppState;

const PAGE_SIZE: u32 = 50;
const MAX_PAGES: usize = 40;

pub struct Sidebar {
    current_view: AppView,
    is_collapsed: bool,
    active_filter: LibraryFilter,
    items: Vec<LibraryItem>,
    is_loading: bool,
    user_id: Option<u64>,
    scroll_handle: ScrollHandle,
    _load_task: Option<Task<()>>,
}

impl EventEmitter<ViewSelected> for Sidebar {}

impl Sidebar {
    pub fn new(current_view: AppView) -> Self {
        Self {
            current_view,
            is_collapsed: false,
            active_filter: LibraryFilter::Playlists,
            items: Vec::new(),
            is_loading: true,
            user_id: None,
            scroll_handle: ScrollHandle::new(),
            _load_task: None,
        }
    }

    pub fn load_library(&mut self, cx: &mut Context<Self>) {
        self._load_task = Some(cx.spawn(async move |this, cx| {
            let mut cursor = String::new();
            let mut offset = 0;
            for _ in 0..MAX_PAGES {
                let page = cx.read_global(|state: &AppState, _| {
                    let client = state.tidal_client.clone();
                    let cursor = cursor.clone();
                    state.spawn(async move {
                        let mut client = client.lock().await;
                        let user_id = client.tokens.as_ref().and_then(|t| t.user_id);
                        client
                            .get_playlist_folders(PlaylistFolderQuery {
                                folder_id: "root",
                                include_only: "",
                                offset,
                                limit: PAGE_SIZE,
                                order: "DATE_UPDATED",
                                order_direction: "DESC",
                                cursor: &cursor,
                            })
                            .await
                            .map(|body| (user_id, body))
                    })
                });
                let (user_id, body) = match page.await {
                    Ok(Ok(page)) => page,
                    Ok(Err(e)) => {
                        log::warn!("[sidebar] playlists failed to load: {e}");
                        break;
                    }
                    Err(message) => {
                        log::warn!("[sidebar] playlists failed to load: {message}");
                        break;
                    }
                };
                let (items, next_cursor) = parse_folder_page(&body);
                let is_empty_page = items.is_empty();
                offset += items.len() as u32;
                let is_updated = this
                    .update(cx, |this, cx| {
                        this.user_id = user_id.or(this.user_id);
                        this.items.extend(items);
                        this.is_loading = false;
                        cx.notify();
                    })
                    .is_ok();
                match next_cursor {
                    Some(next) if is_updated && !is_empty_page => cursor = next,
                    _ => break,
                }
            }
            this.update(cx, |this, cx| {
                this.is_loading = false;
                cx.notify();
            })
            .ok();
        }));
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
