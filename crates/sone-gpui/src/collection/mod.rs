mod edits;
mod failure;
mod heart;
mod recents;
#[cfg(test)]
pub mod test_support;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::*;
use sone_core::ErrorKind;
use sone_store::{Favorite, FolderEntry, FolderItem, StoreError, ROOT_FOLDER_ID};
use sone_sync::{Collection, CollectionChanged, CollectionEvent, CollectionKind, SyncTrigger};
use tidal_client::tidal_api::FavoriteKind;

pub use edits::{show_failure, toggle_favorite, toggle_favorite_with_notice};
pub use failure::describe_failure;
pub use heart::{HeartButton, HeartTarget};
pub use recents::RecentKind;

use crate::backend::AppState;

struct GlobalLibrary(Entity<Library>);

impl Global for GlobalLibrary {}

pub struct SessionRejected;

pub struct PlaylistItemRemoved {
    pub uuid: String,
    pub index: u32,
}

#[derive(Default)]
struct LibraryRows {
    favorites: HashMap<FavoriteKind, Vec<Favorite>>,
    folders: HashMap<String, Vec<FolderEntry>>,
}

pub struct Library {
    collection: Collection,
    favorite_ids: HashMap<FavoriteKind, HashSet<String>>,
    favorites: HashMap<FavoriteKind, Arc<Vec<Favorite>>>,
    folders: HashMap<String, Rc<Vec<FolderEntry>>>,
    is_restored: bool,
    has_synced: bool,
    sync_error: Option<ErrorKind>,
    sync_count: usize,
    failed_reads: HashSet<CollectionKind>,
    recent_ids: HashMap<RecentKind, Vec<String>>,
    reload_tasks: HashMap<CollectionKind, Task<()>>,
    pending_reloads: HashSet<CollectionKind>,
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

    pub fn is_loading_favorites(&self, kind: FavoriteKind) -> bool {
        let is_reloading = self
            .pending_reloads
            .contains(&CollectionKind::Favorites(kind));
        match self.favorites.get(&kind) {
            Some(rows) => rows.is_empty() && (!self.has_synced || is_reloading),
            None => is_reloading,
        }
    }

    pub fn favorites_error(&self, kind: FavoriteKind) -> Option<ErrorKind> {
        let is_empty = self.favorites.get(&kind).is_none_or(|rows| rows.is_empty());
        let is_read_failed = self.failed_reads.contains(&CollectionKind::Favorites(kind));
        match is_read_failed {
            true => Some(ErrorKind::Internal),
            false => self.sync_error.filter(|_| is_empty),
        }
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

    pub fn is_favorite(&self, kind: FavoriteKind, id: &str) -> bool {
        self.favorite_ids
            .get(&kind)
            .is_some_and(|ids| ids.contains(id))
    }

    pub fn favorites(&self, kind: FavoriteKind) -> Arc<Vec<Favorite>> {
        self.favorites.get(&kind).cloned().unwrap_or_default()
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
        for (kind, favorites) in rows.favorites {
            let ids = favorites.iter().map(|row| row.id.clone()).collect();
            self.favorite_ids.insert(kind, ids);
            self.favorites.insert(kind, Arc::new(favorites));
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
            rows.favorites.insert(kind, store.favorites(kind)?);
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
