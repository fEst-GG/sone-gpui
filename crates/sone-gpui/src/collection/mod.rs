mod edits;
mod failure;
mod favorites;
mod heart;
mod opened;
mod pins;
mod recents;
#[cfg(test)]
pub mod test_support;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui_kit::*;
use sone_core::ErrorKind;
use sone_store::{FolderEntry, FolderItem, StoreError, ROOT_FOLDER_ID};
use sone_sync::{Collection, CollectionChanged, CollectionEvent, CollectionKind, SyncTrigger};
use tidal_client::tidal_api::FavoriteKind;

pub use edits::{show_failure, toggle_favorite, toggle_favorite_with_notice};
pub use failure::describe_failure;
use favorites::{read_favorites, FavoriteRows, StoredFavorites};
pub use heart::{HeartButton, HeartTarget};
pub use recents::RecentKind;

use crate::backend::AppState;

struct GlobalLibrary(Entity<Library>);

impl Global for GlobalLibrary {}

pub struct SessionRejected;

pub struct PlaylistItemRemoved {
    pub uuid: String,
    pub item_id: String,
}

#[derive(Default)]
struct LibraryRows {
    favorites: HashMap<FavoriteKind, FavoriteRows>,
    folders: HashMap<String, Vec<FolderEntry>>,
}

pub struct Library {
    collection: Collection,
    favorite_ids: HashMap<FavoriteKind, HashSet<String>>,
    favorites: HashMap<FavoriteKind, StoredFavorites>,
    folders: HashMap<String, Rc<Vec<FolderEntry>>>,
    is_restored: bool,
    has_synced: bool,
    sync_error: Option<ErrorKind>,
    sync_count: usize,
    failed_reads: HashSet<CollectionKind>,
    recent_ids: HashMap<RecentKind, Vec<String>>,
    reload_tasks: HashMap<CollectionKind, Task<()>>,
    pending_reloads: HashSet<CollectionKind>,
    pinned_keys: Vec<String>,
    opened_keys: Vec<String>,
    _opened_task: Option<Task<()>>,
    is_pins_edited: bool,
    _pins_task: Option<Task<()>>,
    _recents_task: Option<Task<()>>,
    _event_task: Option<Task<()>>,
}

impl EventEmitter<CollectionChanged> for Library {}
impl EventEmitter<SessionRejected> for Library {}
impl EventEmitter<PlaylistItemRemoved> for Library {}

impl Library {
    pub fn init(cx: &mut App) {
        let state = AppState::global(cx);
        let collection = state.collection.clone();
        let events = state.take_collection_events();
        let is_signed_in = state.tidal_client.user_id().is_some();
        let library = cx.new(|cx| {
            let mut library = Self::new(collection, cx);
            library._event_task = events.map(|mut events| {
                cx.spawn(async move |this, cx| {
                    while let Some(event) = events.recv().await {
                        let is_alive = this
                            .update(cx, |this, cx| this.handle_event(event, cx))
                            .is_ok();
                        if !is_alive {
                            break;
                        }
                    }
                })
            });
            library
        });
        cx.set_global(GlobalLibrary(library));
        if is_signed_in {
            Self::request_sync(SyncTrigger::Startup, cx);
        }
    }

    fn new(collection: Collection, cx: &mut Context<Self>) -> Self {
        let mut library = Self {
            collection,
            favorite_ids: HashMap::new(),
            favorites: HashMap::new(),
            folders: HashMap::new(),
            is_restored: false,
            has_synced: false,
            sync_error: None,
            sync_count: 0,
            failed_reads: HashSet::new(),
            recent_ids: HashMap::new(),
            reload_tasks: HashMap::new(),
            pending_reloads: HashSet::new(),
            pinned_keys: Vec::new(),
            opened_keys: Vec::new(),
            _opened_task: None,
            is_pins_edited: false,
            _pins_task: None,
            _recents_task: None,
            _event_task: None,
        };
        library.restore(cx);
        library
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalLibrary>().0.clone()
    }

    pub fn request_sync(trigger: SyncTrigger, cx: &App) {
        AppState::global(cx).collection.requester().request(trigger);
    }

    pub fn collection(&self) -> &Collection {
        &self.collection
    }

    pub fn is_loading(&self) -> bool {
        !self.is_restored || (!self.has_synced && self.root_entries().is_empty())
    }

    pub fn is_unreachable(&self) -> bool {
        self.sync_error == Some(ErrorKind::Network)
    }

    pub fn mark_reachable(&mut self, cx: &mut Context<Self>) {
        if self.is_unreachable() {
            self.sync_error = None;
            cx.notify();
            Self::request_sync(SyncTrigger::NetworkRecovered, cx);
        }
    }

    pub fn sync_count(&self) -> usize {
        self.sync_count
    }

    pub fn folder_entries(&self, folder_id: &str) -> Rc<Vec<FolderEntry>> {
        self.folders.get(folder_id).cloned().unwrap_or_default()
    }

    pub fn root_entries(&self) -> Rc<Vec<FolderEntry>> {
        self.folder_entries(ROOT_FOLDER_ID)
    }

    pub fn restore(&mut self, cx: &mut Context<Self>) {
        for kind in FavoriteKind::ALL {
            self.reload(CollectionKind::Favorites(kind), cx);
        }
        self.reload(CollectionKind::Library, cx);
        self.restore_recents(cx);
        self.restore_pins(cx);
        self.restore_opened(cx);
    }

    fn reload(&mut self, kind: CollectionKind, cx: &mut Context<Self>) {
        let collection = self.collection.clone();
        let read_task = cx
            .background_executor()
            .spawn(async move { read_rows(&collection, kind) });
        let task = cx.spawn(async move |this, cx| {
            let result = read_task.await;
            this.update(cx, |this, cx| {
                this.pending_reloads.remove(&kind);
                match result {
                    Ok(rows) => {
                        this.failed_reads.remove(&kind);
                        this.replace_rows(rows, cx);
                    }
                    Err(e) => {
                        log::warn!("[library] {e}");
                        this.failed_reads.insert(kind);
                        cx.notify();
                    }
                }
            })
            .ok();
        });
        self.pending_reloads.insert(kind);
        self.reload_tasks.insert(kind, task);
    }

    fn replace_rows(&mut self, rows: LibraryRows, cx: &mut Context<Self>) {
        for (kind, rows) in rows.favorites {
            self.replace_favorites(kind, rows);
        }
        if !rows.folders.is_empty() {
            self.folders = rows
                .folders
                .into_iter()
                .map(|(id, entries)| (id, Rc::new(entries)))
                .collect();
            self.is_restored = true;
        }
        cx.notify();
    }

    fn handle_event(&mut self, event: CollectionEvent, cx: &mut Context<Self>) {
        match event {
            CollectionEvent::Changed(change) => {
                if change.kind != CollectionKind::TrackLists {
                    self.reload(change.kind, cx);
                }
                cx.emit(change);
            }
            CollectionEvent::AccountChanged => {
                self.has_synced = false;
                self.sync_error = None;
                self.clear_recents(cx);
                self.clear_pins(cx);
                self.clear_opened(cx);
                for kind in FavoriteKind::ALL {
                    self.reload(CollectionKind::Favorites(kind), cx);
                }
                self.reload(CollectionKind::Library, cx);
            }
            CollectionEvent::Synced => self.mark_synced(cx),
            CollectionEvent::SyncFailed(kind) => {
                self.has_synced = true;
                self.sync_error = Some(kind);
                if kind == ErrorKind::SessionExpired {
                    cx.emit(SessionRejected);
                }
                cx.notify();
            }
        }
    }

    pub fn mark_synced(&mut self, cx: &mut Context<Self>) {
        self.has_synced = true;
        self.sync_error = None;
        self.sync_count += 1;
        cx.notify();
    }
}

fn read_rows(collection: &Collection, kind: CollectionKind) -> Result<LibraryRows, StoreError> {
    let store = collection.store();
    let mut rows = LibraryRows::default();
    match kind {
        CollectionKind::Favorites(kind) => {
            rows.favorites.insert(kind, read_favorites(store, kind)?);
        }
        CollectionKind::Library => {
            let mut folder_ids = vec![ROOT_FOLDER_ID.to_string()];
            while let Some(folder_id) = folder_ids.pop() {
                let entries = store.folder_entries(&folder_id)?;
                folder_ids.extend(entries.iter().filter_map(|entry| match &entry.item {
                    FolderItem::Folder(folder) => Some(folder.id.clone()),
                    FolderItem::Playlist(_) => None,
                }));
                rows.folders.insert(folder_id, entries);
            }
        }
        CollectionKind::TrackLists => {}
    }
    Ok(rows)
}
