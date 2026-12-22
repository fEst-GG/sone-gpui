use std::collections::{HashMap, HashSet};

use sone_core::{now_secs, ErrorKind};
use sone_store::{Favorite, ItemChanges, SyncState};
use tidal_client::tidal_api::{find_next_offset, Conditional, FavoriteKind};

use super::SyncMode;
use crate::collection::FAVORITES_COLLECTION;
use crate::event::CollectionKind;
use crate::payload::to_favorite;
use crate::pending_edits::EditMarker;
use crate::{Collection, CollectionError};

const MAX_PAGES: u32 = 200;
const LISTED_KINDS: [FavoriteKind; 5] = [
    FavoriteKind::Track,
    FavoriteKind::Album,
    FavoriteKind::Artist,
    FavoriteKind::Playlist,
    FavoriteKind::Video,
];

struct FavoritesListing {
    favorites: Vec<Favorite>,
    is_complete: bool,
}

impl Collection {
    pub(super) async fn sync_favorites(
        &self,
        user_id: u64,
        mode: SyncMode,
    ) -> Result<(), CollectionError> {
        let marker = self.pending_edits.marker();
        let stored_state = self.store.sync_state(FAVORITES_COLLECTION)?;
        let etag = stored_state
            .etag
            .as_deref()
            .filter(|_| mode == SyncMode::Delta);
        match self.client.get_favorite_ids(user_id, etag).await {
            Ok(Conditional::NotModified) => {}
            Ok(Conditional::Modified { value, etag }) => {
                let is_complete = self.apply_ids(user_id, value, mode, marker).await?;
                let is_settled = is_complete && !self.pending_edits.has_favorite_edits(marker);
                self.store.set_sync_state(
                    FAVORITES_COLLECTION,
                    &SyncState {
                        etag: etag.filter(|_| is_settled),
                        synced_at_secs: now_secs(),
                        ..SyncState::default()
                    },
                )?;
            }
            Err(error) if matches!(error.kind(), ErrorKind::Rejected | ErrorKind::Internal) => {
                log::warn!("[sync] favorites/ids failed: {}", error.log_safe());
                for kind in LISTED_KINDS {
                    self.replace_kind(user_id, kind, marker).await?;
                }
            }
            Err(error) => return Err(error.into()),
        }
        self.replace_kind(user_id, FavoriteKind::Mix, marker)
            .await?;
        self.pending_edits.confirm_favorites(marker);
        Ok(())
    }

    async fn apply_ids(
        &self,
        user_id: u64,
        mut ids_by_kind: HashMap<FavoriteKind, Vec<String>>,
        mode: SyncMode,
        marker: EditMarker,
    ) -> Result<bool, CollectionError> {
        let mut is_complete = true;
        for kind in LISTED_KINDS {
            let Some(listed_ids) = ids_by_kind.remove(&kind) else {
                self.replace_kind(user_id, kind, marker).await?;
                is_complete = false;
                continue;
            };
            let server_ids: HashSet<String> = listed_ids.into_iter().collect();
            let stored_ids = self.store.favorite_ids(kind)?;
            let blank_ids = self.store.favorite_ids_without_item(kind)?;
            let new_ids: HashSet<String> = server_ids
                .iter()
                .filter(|id| !stored_ids.contains(*id) || blank_ids.contains(*id))
                .cloned()
                .collect();
            let is_listing_needed = mode == SyncMode::Full || !new_ids.is_empty();
            let mut favorites = Vec::new();
            if is_listing_needed {
                let wanted_ids = (mode == SyncMode::Delta).then_some(&new_ids);
                let listing = self.list_favorites(user_id, kind, wanted_ids).await?;
                favorites = listing.favorites;
                favorites.retain(|favorite| match mode {
                    SyncMode::Full => server_ids.contains(&favorite.id),
                    SyncMode::Delta => new_ids.contains(&favorite.id),
                });
            }
            let described_ids: HashSet<&String> = favorites.iter().map(|f| &f.id).collect();
            let placeholder_rows: Vec<Favorite> = new_ids
                .iter()
                .filter(|id| !described_ids.contains(id) && !stored_ids.contains(*id))
                .map(|id| Favorite {
                    id: id.clone(),
                    added_at: String::new(),
                    item: serde_json::Value::Null,
                })
                .collect();
            favorites.extend(placeholder_rows);
            let removed_ids = stored_ids.difference(&server_ids).cloned().collect();
            self.store_favorites(user_id, kind, favorites, removed_ids, marker)?;
        }
        Ok(is_complete)
    }

    async fn replace_kind(
        &self,
        user_id: u64,
        kind: FavoriteKind,
        marker: EditMarker,
    ) -> Result<(), CollectionError> {
        let listing = self.list_favorites(user_id, kind, None).await?;
        let mut removed_ids = Vec::new();
        if listing.is_complete {
            let server_ids: HashSet<&String> = listing.favorites.iter().map(|f| &f.id).collect();
            removed_ids = self
                .store
                .favorite_ids(kind)?
                .into_iter()
                .filter(|id| !server_ids.contains(id))
                .collect();
        }
        self.store_favorites(user_id, kind, listing.favorites, removed_ids, marker)
    }

    async fn list_favorites(
        &self,
        user_id: u64,
        kind: FavoriteKind,
        wanted_ids: Option<&HashSet<String>>,
    ) -> Result<FavoritesListing, CollectionError> {
        let mut favorites: Vec<Favorite> = Vec::new();
        let mut missing_ids = wanted_ids.cloned();
        let mut cursor = None;
        let mut offset = 0;
        let window = kind.max_page_size();
        for _ in 0..MAX_PAGES {
            let page = self
                .client
                .get_favorites_page(user_id, kind, offset, cursor.as_deref())
                .await?;
            for (entry, position) in page.entries.into_iter().zip(offset..) {
                if let Some(missing_ids) = &mut missing_ids {
                    missing_ids.remove(&entry.id);
                }
                let mut favorite = to_favorite(entry);
                if favorite.added_at.is_empty() {
                    favorite.added_at = format!("0000-{:06}", 999_999 - position);
                }
                favorites.push(favorite);
            }
            let has_more = match (&page.cursor, page.total_number_of_items) {
                (Some(next_cursor), _) => cursor.as_ref() != Some(next_cursor),
                (None, Some(total)) => find_next_offset(offset, window, total).is_some(),
                (None, None) => page.item_count == window,
            };
            offset += window;
            let is_satisfied = missing_ids.as_ref().is_some_and(HashSet::is_empty);
            if !has_more || is_satisfied {
                return Ok(FavoritesListing {
                    favorites,
                    is_complete: !has_more,
                });
            }
            cursor = page.cursor;
        }
        Ok(FavoritesListing {
            favorites,
            is_complete: false,
        })
    }

    fn store_favorites(
        &self,
        user_id: u64,
        kind: FavoriteKind,
        mut favorites: Vec<Favorite>,
        mut removed_ids: Vec<String>,
        marker: EditMarker,
    ) -> Result<(), CollectionError> {
        self.check_account(user_id)?;
        self.pending_edits.apply_unedited(marker, |is_edited| {
            favorites.retain(|favorite| !is_edited(&(kind, favorite.id.clone())));
            removed_ids.retain(|id| !is_edited(&(kind, id.clone())));
            let stored_rows: HashMap<String, Favorite> = self
                .store
                .favorites(kind)?
                .into_iter()
                .map(|favorite| (favorite.id.clone(), favorite))
                .collect();
            let mut changes = ItemChanges {
                removed_ids: removed_ids.clone(),
                ..ItemChanges::default()
            };
            favorites.retain(|favorite| match stored_rows.get(&favorite.id) {
                None => {
                    changes.added_ids.push(favorite.id.clone());
                    true
                }
                Some(row) if row != favorite => {
                    changes.updated_ids.push(favorite.id.clone());
                    true
                }
                Some(_) => false,
            });
            self.store.apply_favorites(kind, &favorites, &removed_ids)?;
            self.emit_changes(CollectionKind::Favorites(kind), changes);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests;
