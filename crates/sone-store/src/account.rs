use rusqlite::{params, OptionalExtension};

use crate::{LibraryStore, StoreError};

const ACCOUNT_TABLES: [&str; 10] = [
    "account",
    "favorites",
    "playlists",
    "folders",
    "folder_items",
    "sync_state",
    "offline_collections",
    "offline_collection_items",
    "offline_tracks",
    "offline_plays",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub user_id: u64,
    pub country_code: String,
}

impl LibraryStore {
    pub fn account(&self) -> Result<Option<Account>, StoreError> {
        Ok(self
            .lock()
            .query_row("SELECT user_id, country_code FROM account", [], |row| {
                Ok(Account {
                    user_id: row.get::<_, i64>(0)? as u64,
                    country_code: row.get(1)?,
                })
            })
            .optional()?)
    }

    pub fn clear_library(&self) -> Result<(), StoreError> {
        const LIBRARY_TABLES: [&str; 5] = [
            "favorites",
            "playlists",
            "folders",
            "folder_items",
            "sync_state",
        ];
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        for table in LIBRARY_TABLES {
            transaction.execute(&format!("DELETE FROM {table}"), [])?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn set_account(&self, account: &Account) -> Result<(), StoreError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let stored_user_id: Option<i64> = transaction
            .query_row("SELECT user_id FROM account", [], |row| row.get(0))
            .optional()?;
        if stored_user_id != Some(account.user_id as i64) {
            for table in ACCOUNT_TABLES {
                transaction.execute(&format!("DELETE FROM {table}"), [])?;
            }
        }
        transaction.execute(
            "INSERT INTO account (id, user_id, country_code) VALUES (1, ?1, ?2)
             ON CONFLICT (id) DO UPDATE SET country_code = excluded.country_code",
            params![account.user_id as i64, account.country_code],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn session_verified_at_secs(&self) -> Result<u64, StoreError> {
        Ok(self
            .lock()
            .query_row("SELECT verified_at_secs FROM account", [], |row| {
                row.get::<_, i64>(0)
            })
            .optional()?
            .unwrap_or_default() as u64)
    }

    pub fn record_verified_session(&self, user_id: u64, now_secs: u64) -> Result<(), StoreError> {
        self.lock().execute(
            "UPDATE account SET verified_at_secs = ?2 WHERE user_id = ?1",
            params![user_id as i64, now_secs as i64],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tidal_client::tidal_api::FavoriteKind;

    use super::Account;
    use crate::{Favorite, LibraryStore, SyncState};

    fn make_account(user_id: u64) -> Account {
        Account {
            user_id,
            country_code: "DE".into(),
        }
    }

    #[test]
    fn another_account_starts_with_an_empty_library() {
        let store = LibraryStore::open_in_memory().unwrap();
        store.set_account(&make_account(1)).unwrap();
        store
            .upsert_favorites(
                FavoriteKind::Track,
                &[Favorite {
                    id: "7".into(),
                    added_at: "2026".into(),
                    item: json!({}),
                }],
            )
            .unwrap();

        store.set_account(&make_account(1)).unwrap();
        assert_eq!(store.favorites(FavoriteKind::Track).unwrap().len(), 1);

        store.set_account(&make_account(2)).unwrap();
        assert!(store.favorites(FavoriteKind::Track).unwrap().is_empty());
        assert_eq!(store.account().unwrap(), Some(make_account(2)));
    }

    #[test]
    fn clearing_the_library_keeps_the_account_and_the_preferences() {
        let store = LibraryStore::open_in_memory().unwrap();
        store.set_account(&make_account(1)).unwrap();
        store
            .upsert_favorites(
                FavoriteKind::Track,
                &[Favorite {
                    id: "7".into(),
                    added_at: "2026".into(),
                    item: json!({}),
                }],
            )
            .unwrap();
        store
            .set_sync_state(
                "favorites",
                &SyncState {
                    etag: Some("tag".into()),
                    ..SyncState::default()
                },
            )
            .unwrap();
        store
            .set_preference("recent-playlists", &json!(["a"]))
            .unwrap();

        store.clear_library().unwrap();

        assert!(store.favorites(FavoriteKind::Track).unwrap().is_empty());
        assert_eq!(store.sync_state("favorites").unwrap(), SyncState::default());
        assert_eq!(store.account().unwrap(), Some(make_account(1)));
        assert_eq!(
            store.preference("recent-playlists").unwrap(),
            Some(json!(["a"]))
        );
    }
}
