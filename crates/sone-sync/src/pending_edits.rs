use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use sone_store::{Favorite, StoreError};
use tidal_client::tidal_api::FavoriteKind;

pub(crate) type FavoriteKey = (FavoriteKind, String);

#[derive(Default)]
pub(crate) struct PendingEdits {
    last_ticket: AtomicU64,
    state: Mutex<PendingEditsState>,
}

#[derive(Default)]
struct PendingEditsState {
    sequence: u64,
    generation: u64,
    first_valid_ticket: u64,
    favorites: HashMap<FavoriteKey, FavoriteSlot>,
    settled_favorites: HashMap<FavoriteKey, u64>,
    favorite_tickets: HashMap<FavoriteKey, u64>,
    library_count: usize,
    library_settled_at: u64,
    favorites_confirmed_at: Option<u64>,
}

struct FavoriteSlot {
    edit_count: usize,
    server_row: Option<Favorite>,
    request_lock: Arc<tokio::sync::Mutex<()>>,
}

pub(crate) struct RowEdit {
    pub(crate) stored_row: Option<Favorite>,
    pub(crate) edited_row: Option<Favorite>,
}

pub(crate) struct PendingFavoriteEdit {
    pub(crate) generation: u64,
    pub(crate) edited_row: Option<Favorite>,
    pub(crate) request_lock: Arc<tokio::sync::Mutex<()>>,
}

#[derive(Clone, Copy)]
pub(crate) struct EditMarker(u64);

impl PendingEdits {
    fn lock(&self) -> MutexGuard<'_, PendingEditsState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn marker(&self) -> EditMarker {
        EditMarker(self.lock().sequence)
    }

    pub(crate) fn discard_all(&self) {
        let mut state = self.lock();
        state.sequence += 1;
        state.generation += 1;
        state.first_valid_ticket = self.last_ticket.load(Ordering::Relaxed) + 1;
        state.favorite_tickets.clear();
        state.favorites.clear();
        state.favorites_confirmed_at = None;
    }

    pub(crate) fn reserve_ticket(&self) -> u64 {
        self.last_ticket.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub(crate) fn begin_favorite(
        &self,
        key: &FavoriteKey,
        ticket: u64,
        edit_row: impl FnOnce() -> Result<RowEdit, StoreError>,
    ) -> Result<Option<PendingFavoriteEdit>, StoreError> {
        let mut state = self.lock();
        if ticket < state.first_valid_ticket {
            return Ok(None);
        }
        let last_ticket = state.favorite_tickets.get(key).copied().unwrap_or(0);
        if last_ticket > ticket {
            return Ok(None);
        }
        let RowEdit {
            stored_row,
            edited_row,
        } = edit_row()?;
        state.favorite_tickets.insert(key.clone(), ticket);
        state.sequence += 1;
        let generation = state.generation;
        let slot = state
            .favorites
            .entry(key.clone())
            .or_insert_with(|| FavoriteSlot {
                edit_count: 0,
                server_row: stored_row,
                request_lock: Arc::default(),
            });
        slot.edit_count += 1;
        Ok(Some(PendingFavoriteEdit {
            generation,
            edited_row,
            request_lock: slot.request_lock.clone(),
        }))
    }

    pub(crate) fn is_latest(&self, key: &FavoriteKey, ticket: u64) -> bool {
        self.lock().favorite_tickets.get(key) == Some(&ticket)
    }

    pub(crate) fn server_row(&self, key: &FavoriteKey) -> Option<Favorite> {
        self.lock()
            .favorites
            .get(key)
            .and_then(|slot| slot.server_row.clone())
    }

    pub(crate) fn set_server_row(&self, key: &FavoriteKey, generation: u64, row: Option<Favorite>) {
        let mut state = self.lock();
        if generation != state.generation {
            return;
        }
        if let Some(slot) = state.favorites.get_mut(key) {
            slot.server_row = row;
        }
    }

    pub(crate) fn settle_favorite(&self, key: &FavoriteKey, generation: u64) -> bool {
        let mut state = self.lock();
        if generation != state.generation {
            return false;
        }
        state.sequence += 1;
        let sequence = state.sequence;
        state.settled_favorites.insert(key.clone(), sequence);
        if let Some(slot) = state.favorites.get_mut(key) {
            slot.edit_count -= 1;
            if slot.edit_count == 0 {
                state.favorites.remove(key);
            }
        }
        true
    }

    pub(crate) fn apply_unedited<T>(
        &self,
        since: EditMarker,
        apply: impl FnOnce(&dyn Fn(&FavoriteKey) -> bool) -> T,
    ) -> T {
        let state = self.lock();
        apply(&|key| {
            let is_settled_since = state
                .settled_favorites
                .get(key)
                .is_some_and(|sequence| *sequence > since.0);
            state.favorites.contains_key(key) || is_settled_since
        })
    }

    pub(crate) fn has_favorite_edits(&self, since: EditMarker) -> bool {
        let state = self.lock();
        !state.favorites.is_empty()
            || state
                .settled_favorites
                .values()
                .any(|sequence| *sequence > since.0)
    }

    pub(crate) fn confirm_favorites(&self, since: EditMarker) {
        self.lock().favorites_confirmed_at = Some(since.0);
    }

    pub(crate) fn with_confirmation<T>(&self, action: impl FnOnce(bool) -> T) -> T {
        let state = self.lock();
        let are_favorites_confirmed = state.favorites_confirmed_at.is_some_and(|sequence| {
            state.favorites.is_empty()
                && state
                    .settled_favorites
                    .values()
                    .all(|settled_at| *settled_at <= sequence)
        });
        action(are_favorites_confirmed)
    }

    pub(crate) fn begin_library(&self) {
        let mut state = self.lock();
        state.sequence += 1;
        state.library_count += 1;
    }

    pub(crate) fn settle_library(&self) {
        let mut state = self.lock();
        state.sequence += 1;
        state.library_count -= 1;
        state.library_settled_at = state.sequence;
    }

    pub(crate) fn is_library_edited(&self, since: EditMarker) -> bool {
        let state = self.lock();
        state.library_count > 0 || state.library_settled_at > since.0
    }
}

#[cfg(test)]
mod tests {
    use tidal_client::tidal_api::FavoriteKind;

    use super::{FavoriteKey, PendingEdits, RowEdit};

    fn key() -> FavoriteKey {
        (FavoriteKind::Track, "7".to_string())
    }

    fn begin(edits: &PendingEdits) -> u64 {
        let ticket = edits.reserve_ticket();
        let pending_edit = edits
            .begin_favorite(&key(), ticket, || {
                Ok(RowEdit {
                    stored_row: None,
                    edited_row: None,
                })
            })
            .unwrap()
            .unwrap();
        pending_edit.generation
    }

    #[test]
    fn a_discard_withdraws_the_confirmation_of_the_favorites() {
        let edits = PendingEdits::default();
        edits.confirm_favorites(edits.marker());
        assert!(edits.with_confirmation(|is_confirmed| is_confirmed));

        edits.discard_all();

        assert!(!edits.with_confirmation(|is_confirmed| is_confirmed));
    }

    #[test]
    fn a_discard_drops_the_slots_of_the_edits_in_flight() {
        let edits = PendingEdits::default();
        begin(&edits);
        edits.discard_all();

        let marker = edits.marker();

        assert!(!edits.has_favorite_edits(marker));
    }

    #[test]
    fn an_edit_discarded_in_flight_cannot_settle_the_next_accounts_slot() {
        let edits = PendingEdits::default();
        let discarded_generation = begin(&edits);
        edits.discard_all();
        begin(&edits);

        assert!(!edits.settle_favorite(&key(), discarded_generation));

        let marker = edits.marker();
        assert!(edits.has_favorite_edits(marker));
    }

    #[test]
    fn an_edit_discarded_in_flight_cannot_set_the_next_accounts_server_row() {
        let edits = PendingEdits::default();
        let discarded_generation = begin(&edits);
        edits.discard_all();
        begin(&edits);

        edits.set_server_row(
            &key(),
            discarded_generation,
            Some(sone_store::Favorite {
                id: "7".into(),
                added_at: String::new(),
                item: serde_json::Value::Null,
            }),
        );

        assert_eq!(edits.server_row(&key()), None);
    }
}
