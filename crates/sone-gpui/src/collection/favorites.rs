use std::collections::HashSet;
use std::sync::Arc;

use sone_core::ErrorKind;
use sone_store::{Favorite, LibraryStore, StoreError};
use sone_sync::CollectionKind;
use tidal_client::tidal_api::FavoriteKind;

use super::Library;

pub(super) struct FavoriteRows {
    ids: HashSet<String>,
    kept_rows: Vec<Favorite>,
}

#[derive(Default)]
pub(super) struct StoredFavorites {
    revision: usize,
    is_empty: bool,
    pub(super) kept_rows: Arc<Vec<Favorite>>,
}

impl Library {
    pub fn is_loading_favorites(&self, kind: FavoriteKind) -> bool {
        let is_reloading = self
            .pending_reloads
            .contains(&CollectionKind::Favorites(kind));
        match self.favorites.get(&kind) {
            Some(stored_favorites) => {
                stored_favorites.is_empty && (!self.has_synced || is_reloading)
            }
            None => is_reloading,
        }
    }

    pub fn favorites_error(&self, kind: FavoriteKind) -> Option<ErrorKind> {
        let is_empty = self
            .favorites
            .get(&kind)
            .is_none_or(|stored_favorites| stored_favorites.is_empty);
        let is_read_failed = self.failed_reads.contains(&CollectionKind::Favorites(kind));
        match is_read_failed {
            true => Some(ErrorKind::Internal),
            false => self.sync_error.filter(|_| is_empty),
        }
    }

    pub fn is_favorite(&self, kind: FavoriteKind, id: &str) -> bool {
        self.favorite_ids
            .get(&kind)
            .is_some_and(|ids| ids.contains(id))
    }

    pub fn favorites(&self, kind: FavoriteKind) -> Arc<Vec<Favorite>> {
        debug_assert!(keeps_rows(kind), "{kind:?} rows stay in the store");
        self.favorites
            .get(&kind)
            .map(|stored_favorites| stored_favorites.kept_rows.clone())
            .unwrap_or_default()
    }

    pub fn favorite_count(&self, kind: FavoriteKind) -> usize {
        self.favorite_ids.get(&kind).map_or(0, HashSet::len)
    }

    pub fn favorites_revision(&self, kind: FavoriteKind) -> usize {
        self.favorites
            .get(&kind)
            .map_or(0, |stored_favorites| stored_favorites.revision)
    }

    pub(super) fn replace_favorites(&mut self, kind: FavoriteKind, rows: FavoriteRows) {
        let stored_favorites = StoredFavorites {
            revision: self.favorites_revision(kind) + 1,
            is_empty: rows.ids.is_empty(),
            kept_rows: Arc::new(rows.kept_rows),
        };
        self.favorites.insert(kind, stored_favorites);
        self.favorite_ids.insert(kind, rows.ids);
    }
}

fn keeps_rows(kind: FavoriteKind) -> bool {
    !matches!(kind, FavoriteKind::Track | FavoriteKind::Video)
}

pub(super) fn read_favorites(
    store: &LibraryStore,
    kind: FavoriteKind,
) -> Result<FavoriteRows, StoreError> {
    if !keeps_rows(kind) {
        return Ok(FavoriteRows {
            ids: store.favorite_ids(kind)?,
            kept_rows: Vec::new(),
        });
    }
    let kept_rows = store.favorites(kind)?;
    let ids = kept_rows.iter().map(|row| row.id.clone()).collect();
    Ok(FavoriteRows { ids, kept_rows })
}
