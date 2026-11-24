use rusqlite::{params, OptionalExtension};

use crate::{LibraryStore, StoreError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncState {
    pub etag: Option<String>,
    pub cursor: Option<String>,
    pub last_modified: Option<String>,
    pub synced_at_secs: u64,
}

impl LibraryStore {
    pub fn sync_state(&self, collection: &str) -> Result<SyncState, StoreError> {
        Ok(self
            .lock()
            .query_row(
                "SELECT etag, cursor, last_modified, synced_at_secs
                 FROM sync_state WHERE collection = ?1",
                params![collection],
                |row| {
                    Ok(SyncState {
                        etag: row.get(0)?,
                        cursor: row.get(1)?,
                        last_modified: row.get(2)?,
                        synced_at_secs: row.get::<_, i64>(3)? as u64,
                    })
                },
            )
            .optional()?
            .unwrap_or_default())
    }

    pub fn set_sync_state(&self, collection: &str, state: &SyncState) -> Result<(), StoreError> {
        self.lock().execute(
            "INSERT OR REPLACE INTO sync_state
             (collection, etag, cursor, last_modified, synced_at_secs)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                collection,
                state.etag,
                state.cursor,
                state.last_modified,
                state.synced_at_secs as i64
            ],
        )?;
        Ok(())
    }

    pub fn clear_etag(&self, collection: &str) -> Result<(), StoreError> {
        self.lock().execute(
            "UPDATE sync_state SET etag = NULL WHERE collection = ?1",
            params![collection],
        )?;
        Ok(())
    }

    pub fn current_time(&self) -> Result<String, StoreError> {
        Ok(self.lock().query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%f+0000', 'now')",
            [],
            |row| row.get(0),
        )?)
    }
}
