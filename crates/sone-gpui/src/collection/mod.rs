mod failure;
mod heart;
#[cfg(test)]
pub mod test_support;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::rc::Rc;

use gpui_kit::*;
use serde_json::Value;
use sone_core::ErrorKind;
use sone_store::{Favorite, FolderEntry, FolderItem, StoreError, ROOT_FOLDER_ID};
use sone_sync::{
    Collection, CollectionChanged, CollectionError, CollectionEvent, CollectionKind, SyncTrigger,
};
use tidal_client::tidal_api::FavoriteKind;

pub use failure::describe_failure;
pub use heart::{HeartButton, HeartTarget};

use crate::backend::AppState;
use crate::toast::{ToastKind, Toaster};

struct GlobalLibrary(Entity<Library>);

impl Global for GlobalLibrary {}

pub struct SessionRejected;

#[derive(Default)]
struct LibraryRows {
    favorites: HashMap<FavoriteKind, Vec<Favorite>>,
    folders: HashMap<String, Vec<FolderEntry>>,
}

pub struct Library {
    collection: Collection,
    favorite_ids: HashMap<FavoriteKind, HashSet<String>>,
    favorites: HashMap<FavoriteKind, Rc<Vec<Favorite>>>,
    folders: HashMap<String, Rc<Vec<FolderEntry>>>,
    is_restored: bool,
    has_synced: bool,
    reload_tasks: HashMap<CollectionKind, Task<()>>,
    _event_task: Option<Task<()>>,
}

impl EventEmitter<CollectionChanged> for Library {}
impl EventEmitter<SessionRejected> for Library {}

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
            reload_tasks: HashMap::new(),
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

    pub fn is_favorite(&self, kind: FavoriteKind, id: &str) -> bool {
        self.favorite_ids
            .get(&kind)
            .is_some_and(|ids| ids.contains(id))
    }

    pub fn favorites(&self, kind: FavoriteKind) -> Rc<Vec<Favorite>> {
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
    }

    fn reload(&mut self, kind: CollectionKind, cx: &mut Context<Self>) {
        let collection = self.collection.clone();
        let read = cx
            .background_executor()
            .spawn(async move { read_rows(&collection, kind) });
        let task = cx.spawn(async move |this, cx| {
            let result = read.await;
            this.update(cx, |this, cx| match result {
                Ok(rows) => this.replace_rows(rows, cx),
                Err(e) => log::warn!("[library] {e}"),
            })
            .ok();
        });
        self.reload_tasks.insert(kind, task);
    }

    fn replace_rows(&mut self, rows: LibraryRows, cx: &mut Context<Self>) {
        for (kind, favorites) in rows.favorites {
            let ids = favorites.iter().map(|row| row.id.clone()).collect();
            self.favorite_ids.insert(kind, ids);
            self.favorites.insert(kind, Rc::new(favorites));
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
                self.reload(change.kind, cx);
                cx.emit(change);
            }
            CollectionEvent::AccountChanged => {
                self.has_synced = false;
                self.restore(cx);
            }
            CollectionEvent::Synced => {
                self.has_synced = true;
                cx.notify();
            }
            CollectionEvent::SyncFailed(kind) => {
                self.has_synced = true;
                if kind == ErrorKind::SessionExpired {
                    cx.emit(SessionRejected);
                }
                cx.notify();
            }
        }
    }

    pub fn set_favorite(
        &mut self,
        kind: FavoriteKind,
        id: &str,
        item: Option<Value>,
        is_favorite: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), ErrorKind>> {
        let ids = self.favorite_ids.entry(kind).or_default();
        if is_favorite {
            ids.insert(id.to_string());
        } else {
            ids.remove(id);
        }
        cx.notify();
        let collection = self.collection.clone();
        let id = id.to_string();
        let edit = AppState::global(cx).spawn_detached(async move {
            collection.set_favorite(kind, &id, item, is_favorite).await
        });
        cx.spawn(async move |this, cx| {
            let result = to_outcome(edit.await);
            if result.is_err() {
                this.update(cx, |this, cx| {
                    this.reload(CollectionKind::Favorites(kind), cx)
                })
                .ok();
            }
            result
        })
    }

    pub fn run_edit<T: Send + 'static, F>(
        &self,
        edit: impl FnOnce(Collection) -> F,
        cx: &App,
    ) -> Task<Result<T, ErrorKind>>
    where
        F: Future<Output = Result<T, CollectionError>> + Send + 'static,
    {
        let edit = AppState::global(cx).spawn_detached(edit(self.collection.clone()));
        cx.spawn(async move |_| to_outcome(edit.await))
    }
}

fn to_outcome<T>(result: Result<Result<T, CollectionError>, String>) -> Result<T, ErrorKind> {
    match result {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => {
            log::warn!("[library] {error}");
            Err(error.kind())
        }
        Err(message) => {
            log::warn!("[library] {message}");
            Err(ErrorKind::Internal)
        }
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
    }
    Ok(rows)
}

pub fn toggle_favorite(
    kind: FavoriteKind,
    id: &str,
    item: Option<Value>,
    failure_message: &'static str,
    cx: &mut App,
) {
    let library = Library::global(cx);
    let task = library.update(cx, |library, cx| {
        let is_favorite = !library.is_favorite(kind, id);
        library.set_favorite(kind, id, item, is_favorite, cx)
    });
    cx.spawn(async move |cx| {
        if let Err(kind) = task.await {
            cx.update(|cx| show_failure(kind, failure_message, cx));
        }
    })
    .detach();
}

pub fn show_failure(kind: ErrorKind, message: &'static str, cx: &mut App) {
    if let Some(message) = describe_failure(kind, message) {
        Toaster::show(message, ToastKind::Error, cx);
    }
}
