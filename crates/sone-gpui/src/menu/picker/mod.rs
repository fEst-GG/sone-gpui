mod choice;
mod commit;
mod rows;
mod view;

use std::collections::HashSet;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use sone_store::{FolderItem, ROOT_FOLDER_ID};

use crate::backend::AppState;
use crate::collection::{Library, RecentKind};
use crate::navigation::{format_folder_subtitle, format_playlist_count, PlaylistSummary};

pub use choice::Choice;
pub use commit::{add_tracks_to_playlist, format_add_failure, show_moved_toast};

#[derive(Clone)]
pub enum PickerPurpose {
    AddTracks(Vec<u64>),
    MovePlaylist(PlaylistSummary),
}

#[derive(Clone)]
pub(super) struct PickerRow {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) subtitle: String,
    pub(super) image: Option<String>,
}

pub enum PickerEvent {
    Closed,
    CreationRequested,
}

pub struct Picker {
    purpose: PickerPurpose,
    is_showing_all: bool,
    search: Entity<InputState>,
    placeholder: &'static str,
    query: String,
    highlighted_index: Option<usize>,
    busy_id: Option<String>,
    chosen_ids: HashSet<String>,
    error: Option<&'static str>,
    focus_handle: FocusHandle,
    _close_task: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<PickerEvent> for Picker {}

impl Focusable for Picker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Picker {
    pub fn new(purpose: PickerPurpose, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = match purpose {
            PickerPurpose::AddTracks(_) => "Find a playlist",
            PickerPurpose::MovePlaylist(_) => "Find a folder",
        };
        let search = cx.new(|cx| InputState::new(window, cx));
        let search_subscription = cx.subscribe(&search, |this, search, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.query = search.read(cx).value().to_string();
                this.highlighted_index = None;
                cx.notify();
            }
        });
        let library_observation = cx.observe(&Library::global(cx), |_, _, cx| cx.notify());
        Self {
            purpose,
            is_showing_all: false,
            search,
            placeholder,
            query: String::new(),
            highlighted_index: None,
            busy_id: None,
            chosen_ids: HashSet::new(),
            error: None,
            focus_handle: cx.focus_handle(),
            _close_task: None,
            _subscriptions: [search_subscription, library_observation],
        }
    }

    pub fn purpose(&self) -> &PickerPurpose {
        &self.purpose
    }

    fn recent_kind(&self) -> RecentKind {
        match self.purpose {
            PickerPurpose::AddTracks(_) => RecentKind::Playlists,
            PickerPurpose::MovePlaylist(_) => RecentKind::Folders,
        }
    }

    fn list_rows(&self, cx: &App) -> Vec<PickerRow> {
        let library = Library::global(cx).read(cx);
        match self.purpose {
            PickerPurpose::AddTracks(_) => {
                let user_id = AppState::global(cx).tidal_client.user_id();
                library
                    .list_own_playlists(user_id)
                    .into_iter()
                    .map(|playlist| PickerRow {
                        subtitle: match playlist.number_of_tracks.or(playlist.number_of_videos) {
                            Some(_) => format_playlist_count(
                                playlist.number_of_tracks,
                                playlist.number_of_videos,
                            ),
                            None => "Playlist".to_string(),
                        },
                        id: playlist.uuid,
                        title: playlist.title,
                        image: playlist.image,
                    })
                    .collect()
            }
            PickerPurpose::MovePlaylist(_) => {
                let mut rows: Vec<PickerRow> = library
                    .folder_entries(ROOT_FOLDER_ID)
                    .iter()
                    .filter_map(|entry| match &entry.item {
                        FolderItem::Folder(folder) => Some(PickerRow {
                            id: folder.id.clone(),
                            title: folder.name.clone(),
                            subtitle: format_folder_subtitle(Some(folder.number_of_items)),
                            image: None,
                        }),
                        FolderItem::Playlist(_) => None,
                    })
                    .collect();
                rows.sort_by_key(|row| row.title.to_lowercase());
                rows
            }
        }
    }

    fn list_matching_rows(&self, cx: &App) -> Vec<PickerRow> {
        let query = self.query.to_lowercase();
        let mut rows = self.list_rows(cx);
        rows.retain(|row| row.title.to_lowercase().contains(&query));
        rows
    }

    fn list_recent_rows(&self, cx: &App) -> Vec<PickerRow> {
        let rows = self.list_rows(cx);
        let recent_rows: Vec<PickerRow> = Library::global(cx)
            .read(cx)
            .recent_ids(self.recent_kind())
            .iter()
            .filter_map(|id| rows.iter().find(|row| row.id == *id).cloned())
            .collect();
        let is_fallback_shown = matches!(self.purpose, PickerPurpose::AddTracks(_));
        if recent_rows.is_empty() && is_fallback_shown {
            return rows.into_iter().take(RecentKind::MAX_COUNT).collect();
        }
        recent_rows
    }

    fn show_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_showing_all = true;
        self.highlighted_index = None;
        self.search
            .update(cx, |search, cx| search.focus(window, cx));
        cx.notify();
    }

    fn show_default(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_showing_all = false;
        self.highlighted_index = None;
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }
}
