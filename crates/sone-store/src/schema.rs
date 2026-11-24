use rusqlite::Connection;

use crate::StoreError;

const MIGRATIONS: &[&str] = &["
CREATE TABLE account (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    user_id INTEGER NOT NULL,
    country_code TEXT NOT NULL
);
CREATE TABLE favorites (
    kind TEXT NOT NULL,
    item_id TEXT NOT NULL,
    added_at TEXT NOT NULL,
    item TEXT NOT NULL,
    PRIMARY KEY (kind, item_id)
) WITHOUT ROWID;
CREATE INDEX favorites_by_date ON favorites (kind, added_at DESC);
CREATE TABLE playlists (
    uuid TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    description TEXT,
    image TEXT,
    duration INTEGER,
    number_of_tracks INTEGER,
    number_of_videos INTEGER,
    creator_id INTEGER,
    creator_name TEXT,
    is_public INTEGER NOT NULL,
    etag TEXT,
    last_modified TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE folders (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    last_modified TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE folder_items (
    folder_id TEXT NOT NULL,
    item_kind TEXT NOT NULL CHECK (item_kind IN ('folder', 'playlist')),
    item_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    added_at TEXT NOT NULL,
    PRIMARY KEY (folder_id, item_kind, item_id)
) WITHOUT ROWID;
CREATE INDEX folder_items_by_item ON folder_items (item_kind, item_id);
CREATE TABLE sync_state (
    collection TEXT PRIMARY KEY,
    etag TEXT,
    cursor TEXT,
    last_modified TEXT,
    synced_at_secs INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE preferences (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;
"];

pub(crate) fn migrate(connection: &mut Connection) -> Result<(), StoreError> {
    let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version as usize > MIGRATIONS.len() {
        return Err(StoreError::NewerSchema(version));
    }
    for (index, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        let transaction = connection.transaction()?;
        transaction.execute_batch(migration)?;
        transaction.pragma_update(None, "user_version", index as u32 + 1)?;
        transaction.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use crate::{LibraryStore, StoreError};

    #[test]
    fn a_reopened_database_keeps_its_schema_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.sqlite");
        LibraryStore::open(&path).unwrap();
        LibraryStore::open(&path).unwrap();

        let version: u32 = Connection::open(&path)
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
    }

    #[test]
    fn a_database_from_a_newer_version_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.sqlite");
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 99)
            .unwrap();

        let result = LibraryStore::open(&path);

        assert!(matches!(result, Err(StoreError::NewerSchema(99))));
    }
}
