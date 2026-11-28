use rusqlite::Connection;

use crate::StoreError;

const MIGRATIONS: &[&str] = &[
    "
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
",
    "
ALTER TABLE account ADD COLUMN verified_at_secs INTEGER NOT NULL DEFAULT 0;
CREATE TABLE offline_collections (
    kind TEXT NOT NULL CHECK (kind IN ('loved_tracks', 'playlist', 'album')),
    id TEXT NOT NULL,
    enabled_at_secs INTEGER NOT NULL,
    header TEXT,
    revision TEXT,
    synced_at_secs INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (kind, id)
) WITHOUT ROWID;
CREATE TABLE offline_collection_items (
    kind TEXT NOT NULL,
    collection_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    track_id INTEGER NOT NULL,
    is_video INTEGER NOT NULL,
    item TEXT NOT NULL,
    PRIMARY KEY (kind, collection_id, position)
) WITHOUT ROWID;
CREATE INDEX offline_collection_items_by_track ON offline_collection_items (track_id);
CREATE TABLE offline_tracks (
    track_id INTEGER PRIMARY KEY,
    queue_position INTEGER NOT NULL,
    is_loved INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL CHECK
        (state IN ('queued', 'downloading', 'ready', 'failed', 'unavailable')),
    attempts INTEGER NOT NULL DEFAULT 0,
    error TEXT,
    retry_at_secs INTEGER NOT NULL DEFAULT 0,
    file_id TEXT,
    fingerprint TEXT,
    segment_sizes TEXT NOT NULL DEFAULT '[]',
    size_bytes INTEGER NOT NULL DEFAULT 0,
    quality TEXT,
    codec TEXT,
    bit_depth INTEGER,
    sample_rate INTEGER,
    track_replay_gain REAL,
    track_peak_amplitude REAL,
    album_replay_gain REAL,
    album_peak_amplitude REAL,
    queued_at_secs INTEGER NOT NULL,
    downloaded_at_secs INTEGER
);
CREATE INDEX offline_tracks_by_state ON offline_tracks (state, queue_position);
CREATE TABLE offline_plays (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    track_id INTEGER NOT NULL,
    source_id TEXT,
    quality TEXT,
    started_at_secs INTEGER NOT NULL,
    ended_at_secs INTEGER NOT NULL,
    end_position_secs REAL NOT NULL
);
",
    "
ALTER TABLE offline_plays ADD COLUMN session_id TEXT;
ALTER TABLE offline_plays ADD COLUMN actual_track_id INTEGER;
ALTER TABLE offline_plays ADD COLUMN source_type TEXT;
ALTER TABLE offline_plays ADD COLUMN audio_mode TEXT;
ALTER TABLE offline_plays ADD COLUMN presentation TEXT;
ALTER TABLE offline_plays ADD COLUMN duration_secs INTEGER NOT NULL DEFAULT 0;
ALTER TABLE offline_plays ADD COLUMN played_secs REAL NOT NULL DEFAULT 0;
UPDATE offline_plays SET
    session_id = lower(hex(randomblob(16))),
    source_type = 'ITEM',
    source_id = CAST(track_id AS TEXT),
    quality = COALESCE(quality, 'LOSSLESS'),
    audio_mode = 'STEREO',
    presentation = 'FULL',
    duration_secs = CAST(end_position_secs AS INTEGER),
    played_secs = end_position_secs;
",
    "
CREATE TABLE offline_covers (
    cover_id TEXT NOT NULL,
    size INTEGER NOT NULL,
    file_id TEXT,
    is_absent INTEGER NOT NULL DEFAULT 0,
    attempts INTEGER NOT NULL DEFAULT 0,
    error TEXT,
    retry_at_secs INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (cover_id, size)
) WITHOUT ROWID;
",
    "
CREATE TABLE image_cache (
    key TEXT PRIMARY KEY,
    size_bytes INTEGER NOT NULL,
    stored_at_secs INTEGER NOT NULL,
    last_used_secs INTEGER NOT NULL
) WITHOUT ROWID;
CREATE INDEX image_cache_by_use ON image_cache (last_used_secs);
",
    "
ALTER TABLE offline_tracks ADD COLUMN cover_id TEXT;
ALTER TABLE offline_collections ADD COLUMN cover_id TEXT;
UPDATE offline_tracks SET cover_id = (
    SELECT MIN(cover_id) FROM (
        SELECT json_extract(i.item, '$.album.cover') AS cover_id
        FROM offline_collection_items i
        WHERE i.track_id = offline_tracks.track_id AND NOT i.is_video AND json_valid(i.item)
        UNION ALL
        SELECT json_extract(f.item, '$.album.cover')
        FROM favorites f
        WHERE f.kind = 'tracks' AND CAST(f.item_id AS INTEGER) = offline_tracks.track_id
          AND json_valid(f.item))
    WHERE typeof(cover_id) = 'text' AND cover_id != '' AND cover_id NOT LIKE 'http%'
      AND cover_id NOT GLOB '*[^0-9A-Za-z-]*');
UPDATE offline_collections SET cover_id = (
    SELECT cover_id FROM (
        SELECT CASE kind
            WHEN 'album' THEN json_extract(header, '$.cover')
            ELSE COALESCE(NULLIF(json_extract(header, '$.squareImage'), ''),
                          NULLIF(json_extract(header, '$.image'), ''))
        END AS cover_id)
    WHERE typeof(cover_id) = 'text' AND cover_id != '' AND cover_id NOT LIKE 'http%'
      AND cover_id NOT GLOB '*[^0-9A-Za-z-]*')
WHERE kind != 'loved_tracks' AND json_valid(header);
",
    "
CREATE TABLE offline_lyrics (
    track_id INTEGER PRIMARY KEY,
    provider TEXT,
    text TEXT,
    synced_text TEXT,
    is_right_to_left INTEGER NOT NULL DEFAULT 0,
    stored_at_secs INTEGER NOT NULL
);
CREATE TRIGGER offline_lyrics_removed AFTER DELETE ON offline_tracks
BEGIN
    DELETE FROM offline_lyrics WHERE track_id = OLD.track_id;
END;
",
    "
ALTER TABLE offline_lyrics ADD COLUMN source_bit INTEGER NOT NULL DEFAULT 1;
ALTER TABLE offline_lyrics ADD COLUMN asked_mask INTEGER NOT NULL DEFAULT 1;
UPDATE offline_lyrics SET source_bit = 2, asked_mask = 3 WHERE provider = 'LRCLIB';
",
];

pub(crate) fn migrate(connection: &mut Connection) -> Result<(), StoreError> {
    migrate_to(connection, MIGRATIONS.len())
}

pub(crate) fn migrate_to(
    connection: &mut Connection,
    target_version: usize,
) -> Result<(), StoreError> {
    let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version as usize > MIGRATIONS.len() {
        return Err(StoreError::NewerSchema(version));
    }
    let pending_migrations = MIGRATIONS[..target_version].iter().enumerate();
    for (index, migration) in pending_migrations.skip(version as usize) {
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
    use tidal_client::tidal_api::FavoriteKind;

    use super::{migrate_to, MIGRATIONS};
    use crate::{Account, LibraryStore, OfflineCollection, OfflineState, StoreError, StoredLyrics};

    const LATEST_VERSION: usize = 8;

    #[test]
    fn the_latest_schema_version_is_the_one_these_tests_upgrade_to() {
        assert_eq!(
            MIGRATIONS.len(),
            LATEST_VERSION,
            "a new migration needs an upgrade test from the version before it and a raised LATEST_VERSION"
        );
    }

    #[test]
    fn a_database_of_version_one_keeps_its_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.sqlite");
        let mut connection = Connection::open(&path).unwrap();
        migrate_to(&mut connection, 1).unwrap();
        connection
            .execute_batch(
                "INSERT INTO account VALUES (1, 7, 'DE');
                 INSERT INTO favorites VALUES ('tracks', '5', '2026', '{\"id\":5}');
                 INSERT INTO preferences VALUES ('recent', '[]');",
            )
            .unwrap();
        drop(connection);

        let store = LibraryStore::open(&path).unwrap();

        let account = Account {
            user_id: 7,
            country_code: "DE".into(),
        };
        assert_eq!(store.account().unwrap(), Some(account));
        let favorites = store.favorites(FavoriteKind::Track).unwrap();
        assert_eq!(favorites[0].item["id"], 5);
        assert!(store.preference("recent").unwrap().is_some());
        assert!(store.offline_collections().unwrap().is_empty());
        assert_eq!(store.session_verified_at_secs().unwrap(), 0);
    }

    #[test]
    fn a_database_of_the_version_before_covers_keeps_its_downloads_and_wants_their_covers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.sqlite");
        let mut connection = Connection::open(&path).unwrap();
        migrate_to(&mut connection, 3).unwrap();
        connection
            .execute_batch(
                "INSERT INTO account VALUES (1, 7, 'DE', 55);
                 INSERT INTO offline_collections (kind, id, enabled_at_secs, header, synced_at_secs)
                    VALUES ('playlist', 'p', 10, '{\"squareImage\":\"pl-img\"}', 20);
                 INSERT INTO offline_collection_items VALUES
                    ('playlist', 'p', 0, 5, 0, '{\"id\":5,\"album\":{\"cover\":\"al-cv\"}}');
                 INSERT INTO offline_tracks (track_id, queue_position, state, file_id, size_bytes,
                    queued_at_secs, downloaded_at_secs)
                    VALUES (5, 1, 'ready', 'abc', 99, 11, 12);
                 INSERT INTO offline_plays (track_id, started_at_secs, ended_at_secs,
                    end_position_secs) VALUES (5, 1, 2, 1.5);",
            )
            .unwrap();
        drop(connection);

        let store = LibraryStore::open(&path).unwrap();

        let track = store.offline_track(5).unwrap().unwrap();
        assert_eq!(track.state, OfflineState::Ready);
        assert_eq!(track.file_id.as_deref(), Some("abc"));
        assert_eq!(track.media.size_bytes, 99);
        assert_eq!(store.session_verified_at_secs().unwrap(), 55);
        assert_eq!(store.offline_collections().unwrap().len(), 1);
        assert_eq!(store.offline_plays().unwrap().len(), 1);
        assert!(store.offline_cover_files().unwrap().is_empty());
        let changes = store.reconcile_offline_covers().unwrap();
        assert_eq!(changes.added_count, 5);
        let gaps = store.offline_cover_gaps().unwrap();
        assert!(gaps.track_errors.contains_key(&5));
        assert!(gaps
            .collections
            .contains(&OfflineCollection::Playlist("p".into())));
    }

    #[test]
    fn a_database_of_the_version_before_the_image_cache_keeps_its_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.sqlite");
        let mut connection = Connection::open(&path).unwrap();
        migrate_to(&mut connection, 4).unwrap();
        connection
            .execute_batch(
                "INSERT INTO account VALUES (1, 7, 'DE', 55);
                 INSERT INTO offline_covers (cover_id, size, file_id) VALUES ('a-b', 160, 'file');
                 INSERT INTO preferences VALUES ('recent', '[]');",
            )
            .unwrap();
        drop(connection);

        let store = LibraryStore::open(&path).unwrap();

        assert_eq!(store.offline_cover_file_ids().unwrap().len(), 1);
        assert!(store.preference("recent").unwrap().is_some());
        assert_eq!(store.session_verified_at_secs().unwrap(), 55);
        assert!(store.image_cache_keys().unwrap().is_empty());
        store.put_image_cache_entry("key", 10, 100, 1000).unwrap();
        assert_eq!(store.image_cache_keys().unwrap().len(), 1);
    }

    #[test]
    fn a_database_of_the_version_before_lyrics_keeps_its_downloads_and_stores_lyrics_for_them() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.sqlite");
        let mut connection = Connection::open(&path).unwrap();
        migrate_to(&mut connection, 6).unwrap();
        connection
            .execute_batch(
                "INSERT INTO account VALUES (1, 7, 'DE', 55);
                 INSERT INTO offline_tracks (track_id, queue_position, state, file_id, size_bytes,
                    queued_at_secs, downloaded_at_secs)
                    VALUES (5, 1, 'ready', 'abc', 99, 11, 12);",
            )
            .unwrap();
        drop(connection);

        let store = LibraryStore::open(&path).unwrap();

        let track = store.offline_track(5).unwrap().unwrap();
        assert_eq!(track.state, OfflineState::Ready);
        assert_eq!(store.offline_lyrics(5).unwrap(), None);
        assert_eq!(store.offline_tracks_without_lyrics(1).unwrap(), [5]);
        let lyrics = StoredLyrics {
            text: Some("words".into()),
            ..StoredLyrics::default()
        };
        assert!(store.save_offline_lyrics(5, &lyrics, 1).unwrap());
        assert_eq!(store.offline_lyrics(5).unwrap(), Some(lyrics));
    }

    #[test]
    fn lyrics_stored_before_source_tracking_are_attributed_to_their_provider() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.sqlite");
        let mut connection = Connection::open(&path).unwrap();
        migrate_to(&mut connection, 7).unwrap();
        connection
            .execute_batch(
                "INSERT INTO account VALUES (1, 7, 'DE', 55);
                 INSERT INTO offline_tracks (track_id, queue_position, state, queued_at_secs)
                    VALUES (5, 1, 'ready', 11), (6, 2, 'ready', 11), (7, 3, 'ready', 11);
                 INSERT INTO offline_lyrics (track_id, provider, text, stored_at_secs)
                    VALUES (5, 'LRCLIB', 'a', 1), (6, 'Musixmatch', 'b', 1);
                 INSERT INTO offline_lyrics (track_id, stored_at_secs) VALUES (7, 1);",
            )
            .unwrap();
        drop(connection);

        let store = LibraryStore::open(&path).unwrap();

        let lrclib = store.offline_lyrics(5).unwrap().unwrap();
        assert_eq!((lrclib.source_bit, lrclib.asked_mask), (2, 3));
        let tidal = store.offline_lyrics(6).unwrap().unwrap();
        assert_eq!((tidal.source_bit, tidal.asked_mask), (1, 1));
        assert_eq!(store.offline_tracks_without_lyrics(3).unwrap(), [7]);
        assert_eq!(store.offline_tracks_without_lyrics(1).unwrap(), [5]);
    }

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
        assert_eq!(version as usize, LATEST_VERSION);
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
