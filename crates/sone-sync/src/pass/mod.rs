mod favorites;
mod library;
mod track_lists;

use sone_core::ErrorKind;

use crate::event::CollectionEvent;
use crate::{Collection, CollectionError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMode {
    Delta,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncScope {
    All,
    Favorites,
    Library,
    TrackLists,
}

impl SyncScope {
    pub(crate) fn merge(self, other: Self) -> Self {
        if self == other {
            self
        } else {
            Self::All
        }
    }
}

impl Collection {
    pub async fn sync(&self, mode: SyncMode, scope: SyncScope) -> Result<(), CollectionError> {
        let result = {
            let _sync = self.sync_lock.lock().await;
            self.run_pass(mode, scope).await
        };
        match &result {
            // A pass over unchanged track lists sends no request, so it proves nothing.
            Ok(()) if scope == SyncScope::TrackLists => {}
            Ok(()) => self.emit(CollectionEvent::Synced),
            Err(error) => {
                log::warn!("[sync] {error}");
                self.emit(CollectionEvent::SyncFailed(error.kind()));
            }
        }
        result
    }

    async fn run_pass(&self, mode: SyncMode, scope: SyncScope) -> Result<(), CollectionError> {
        let user_id = self.user_id()?;
        self.ensure_account(user_id)?;
        let favorites = match scope {
            SyncScope::Library | SyncScope::TrackLists => Ok(()),
            _ => self.sync_favorites(user_id, mode).await,
        };
        if favorites.as_ref().is_err_and(is_connection_lost) {
            return favorites;
        }
        let library = match scope {
            SyncScope::Favorites | SyncScope::TrackLists => Ok(()),
            _ => self.sync_library(user_id, mode).await,
        };
        if library.as_ref().is_err_and(is_connection_lost) {
            return library;
        }
        let track_lists = match scope {
            SyncScope::Favorites => Ok(()),
            _ => self.sync_track_lists(user_id, mode).await,
        };
        favorites.and(library).and(track_lists)?;
        if scope != SyncScope::TrackLists {
            self.record_verified_session(user_id);
        }
        Ok(())
    }
}

fn is_connection_lost(error: &CollectionError) -> bool {
    matches!(
        error.kind(),
        ErrorKind::SessionExpired
            | ErrorKind::RateLimited
            | ErrorKind::Network
            | ErrorKind::Interrupted
    )
}

#[cfg(test)]
mod tests;
