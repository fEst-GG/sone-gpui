use std::sync::{Arc, Mutex, MutexGuard};

use sone_core::SoneError;
use sone_store::{Account, ItemChanges, LibraryStore};
use tidal_client::tidal_api::TidalClient;
use tokio::sync::mpsc;

use crate::event::{CollectionChanged, CollectionEvent, CollectionKind};
use crate::pending_edits::PendingEdits;
use crate::schedule::SyncRequester;
use crate::CollectionError;

#[derive(Clone)]
pub struct Collection {
    pub(crate) client: TidalClient,
    pub(crate) store: Arc<LibraryStore>,
    pub(crate) pending_edits: Arc<PendingEdits>,
    pub(crate) sync_lock: Arc<tokio::sync::Mutex<()>>,
    pub(crate) library_lock: Arc<tokio::sync::Mutex<()>>,
    pub(crate) account_lock: Arc<std::sync::Mutex<()>>,
    pub(crate) requester: SyncRequester,
    event_senders: Arc<Mutex<Vec<mpsc::UnboundedSender<CollectionEvent>>>>,
}

impl Collection {
    pub fn new(
        client: TidalClient,
        store: LibraryStore,
        requester: SyncRequester,
    ) -> (Self, mpsc::UnboundedReceiver<CollectionEvent>) {
        let collection = Self {
            client,
            store: Arc::new(store),
            pending_edits: Arc::default(),
            sync_lock: Arc::default(),
            library_lock: Arc::default(),
            account_lock: Arc::default(),
            requester,
            event_senders: Arc::default(),
        };
        let events = collection.subscribe();
        (collection, events)
    }

    pub fn subscribe(&self) -> mpsc::UnboundedReceiver<CollectionEvent> {
        let (sender, events) = mpsc::unbounded_channel();
        let mut senders = self.event_senders.lock().unwrap_or_else(|e| e.into_inner());
        senders.push(sender);
        events
    }

    pub fn store(&self) -> &Arc<LibraryStore> {
        &self.store
    }

    pub fn client(&self) -> &TidalClient {
        &self.client
    }

    pub fn requester(&self) -> &SyncRequester {
        &self.requester
    }

    pub async fn sign_out(&self) -> Result<(), CollectionError> {
        self.client.set_tokens(None);
        self.pending_edits.discard_all();
        let _sync = self.sync_lock.lock().await;
        let _library = self.library_lock.lock().await;
        let _account = self.lock_account();
        self.store.clear_library()?;
        self.emit(CollectionEvent::AccountChanged);
        Ok(())
    }

    pub(crate) fn lock_account(&self) -> MutexGuard<'_, ()> {
        self.account_lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn user_id(&self) -> Result<u64, CollectionError> {
        self.client
            .user_id()
            .ok_or_else(|| SoneError::NotConfigured("no TIDAL account".into()).into())
    }

    pub(crate) fn ensure_account(&self, user_id: u64) -> Result<(), CollectionError> {
        let account = Account {
            user_id,
            country_code: self.client.country_code(),
        };
        let stored_account = self.store.account()?;
        if stored_account.as_ref() == Some(&account) {
            return Ok(());
        }
        self.store.set_account(&account)?;
        if stored_account.is_none_or(|stored| stored.user_id != user_id) {
            self.emit(CollectionEvent::AccountChanged);
        }
        Ok(())
    }

    pub(crate) fn check_account(&self, user_id: u64) -> Result<(), CollectionError> {
        if self.client.user_id() != Some(user_id) {
            return Err(SoneError::NotConfigured("another TIDAL account".into()).into());
        }
        Ok(())
    }

    pub(crate) fn emit(&self, event: CollectionEvent) {
        let mut senders = self.event_senders.lock().unwrap_or_else(|e| e.into_inner());
        senders.retain(|sender| sender.send(event.clone()).is_ok());
    }

    pub(crate) fn emit_changes(&self, kind: CollectionKind, changes: ItemChanges) {
        if !changes.is_empty() {
            self.emit(CollectionEvent::Changed(CollectionChanged {
                kind,
                changes,
            }));
        }
    }
}

pub(crate) fn folder_collection(folder_id: &str) -> String {
    format!("folder:{folder_id}")
}

pub(crate) const FAVORITES_COLLECTION: &str = "favorites";

#[cfg(test)]
mod tests;
