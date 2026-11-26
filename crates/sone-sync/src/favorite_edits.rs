use serde_json::Value;
use sone_core::ErrorKind;
use sone_store::{Favorite, ItemChanges, StoreError};
use tidal_client::tidal_api::FavoriteKind;

use crate::collection::FAVORITES_COLLECTION;
use crate::event::CollectionKind;
use crate::pass::SyncScope;
use crate::pending_edits::{FavoriteKey, PendingFavoriteEdit, RowEdit};
use crate::schedule::SyncTrigger;
use crate::{Collection, CollectionError};

struct FavoriteEdit<'a> {
    collection: &'a Collection,
    key: &'a FavoriteKey,
    generation: u64,
}

impl Drop for FavoriteEdit<'_> {
    fn drop(&mut self) {
        let is_current = self
            .collection
            .pending_edits
            .settle_favorite(self.key, self.generation);
        if !is_current {
            return;
        }
        let scope = match self.key.0 {
            FavoriteKind::Playlist => SyncScope::All,
            _ => SyncScope::Favorites,
        };
        self.collection
            .requester
            .request(SyncTrigger::EditSettled(scope));
    }
}

pub struct FavoriteChange {
    ticket: u64,
    kind: FavoriteKind,
    id: String,
    item: Option<Value>,
    is_favorite: bool,
}

impl Collection {
    pub fn plan_favorite(
        &self,
        kind: FavoriteKind,
        id: &str,
        item: Option<Value>,
        is_favorite: bool,
    ) -> FavoriteChange {
        FavoriteChange {
            ticket: self.pending_edits.reserve_ticket(),
            kind,
            id: id.to_string(),
            item,
            is_favorite,
        }
    }

    pub async fn set_favorite(
        &self,
        kind: FavoriteKind,
        id: &str,
        item: Option<Value>,
        is_favorite: bool,
    ) -> Result<(), CollectionError> {
        let change = self.plan_favorite(kind, id, item, is_favorite);
        self.apply_favorite(change).await
    }

    pub async fn apply_favorite(&self, change: FavoriteChange) -> Result<(), CollectionError> {
        let FavoriteChange {
            ticket,
            kind,
            id,
            item,
            is_favorite,
        } = change;
        let user_id = self.user_id()?;
        let key = (kind, id);
        let pending_edit = self.begin_favorite_edit(user_id, &key, ticket, item, is_favorite)?;
        let Some(pending_edit) = pending_edit else {
            return Ok(());
        };
        let _edit = FavoriteEdit {
            collection: self,
            key: &key,
            generation: pending_edit.generation,
        };
        let _request = pending_edit.request_lock.lock().await;
        if !self.pending_edits.is_latest(&key, ticket) {
            return Ok(());
        }
        let result = self
            .client
            .set_favorite(user_id, kind, &key.1, is_favorite)
            .await;
        match result {
            Ok(()) => {
                self.pending_edits.set_server_row(
                    &key,
                    pending_edit.generation,
                    pending_edit.edited_row,
                );
                Ok(())
            }
            Err(error) => {
                let is_rejected = error.kind() != ErrorKind::Interrupted;
                if is_rejected {
                    let _account = self.lock_account();
                    if self.check_account(user_id).is_ok()
                        && self.pending_edits.is_latest(&key, ticket)
                    {
                        let server_row = self.pending_edits.server_row(&key);
                        self.put_favorite_row(&key, server_row.as_ref())?;
                    }
                }
                Err(error.into())
            }
        }
    }

    pub(crate) fn begin_favorite_edit(
        &self,
        user_id: u64,
        key: &FavoriteKey,
        ticket: u64,
        item: Option<Value>,
        is_favorite: bool,
    ) -> Result<Option<PendingFavoriteEdit>, CollectionError> {
        let _account = self.lock_account();
        self.check_account(user_id)?;
        self.ensure_account(user_id)?;
        Ok(self
            .pending_edits
            .begin_favorite(key, ticket, || self.edit_row(key, item, is_favorite))?)
    }

    fn edit_row(
        &self,
        key: &FavoriteKey,
        item: Option<Value>,
        is_favorite: bool,
    ) -> Result<RowEdit, StoreError> {
        let (kind, id) = key;
        let stored_row = self.store.find_favorite(*kind, id)?;
        let edited_row = match (is_favorite, &stored_row) {
            (false, _) => None,
            (true, Some(row)) if row.item.is_null() && item.is_some() => Some(Favorite {
                item: item.unwrap_or_default(),
                ..row.clone()
            }),
            (true, Some(row)) => Some(row.clone()),
            (true, None) => Some(Favorite {
                id: id.clone(),
                added_at: self.store.current_time()?,
                item: item.unwrap_or_default(),
            }),
        };
        self.store.clear_etag(FAVORITES_COLLECTION)?;
        self.put_favorite_row(key, edited_row.as_ref())?;
        Ok(RowEdit {
            stored_row,
            edited_row,
        })
    }

    fn put_favorite_row(
        &self,
        key: &FavoriteKey,
        row: Option<&Favorite>,
    ) -> Result<(), StoreError> {
        let (kind, id) = key;
        let is_stored = self.store.find_favorite(*kind, id)?.is_some();
        let mut changes = ItemChanges::default();
        match row {
            Some(row) => {
                self.store
                    .upsert_favorites(*kind, std::slice::from_ref(row))?;
                if !is_stored {
                    changes.added_ids.push(id.clone());
                }
            }
            None => {
                self.store
                    .remove_favorites(*kind, std::slice::from_ref(id))?;
                if is_stored {
                    changes.removed_ids.push(id.clone());
                }
            }
        }
        self.emit_changes(CollectionKind::Favorites(*kind), changes);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
