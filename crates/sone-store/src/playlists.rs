use rusqlite::{params, OptionalExtension, Row, Transaction};

use crate::{LibraryStore, StoreError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Playlist {
    pub uuid: String,
    pub title: String,
    pub description: Option<String>,
    pub image: Option<String>,
    pub duration: Option<u32>,
    pub number_of_tracks: Option<u32>,
    pub number_of_videos: Option<u32>,
    pub creator_id: Option<u64>,
    pub creator_name: Option<String>,
    pub is_public: bool,
    pub last_modified: String,
}

pub(crate) const PLAYLIST_COLUMNS: &str =
    "p.uuid, p.title, p.description, p.image, p.duration, p.number_of_tracks,
     p.number_of_videos, p.creator_id, p.creator_name, p.is_public, p.last_modified";

pub(crate) fn read_playlist(row: &Row, first_column: usize) -> rusqlite::Result<Playlist> {
    let column_at = |offset: usize| first_column + offset;
    Ok(Playlist {
        uuid: row.get(column_at(0))?,
        title: row.get(column_at(1))?,
        description: row.get(column_at(2))?,
        image: row.get(column_at(3))?,
        duration: row.get(column_at(4))?,
        number_of_tracks: row.get(column_at(5))?,
        number_of_videos: row.get(column_at(6))?,
        creator_id: row.get::<_, Option<i64>>(column_at(7))?.map(|id| id as u64),
        creator_name: row.get(column_at(8))?,
        is_public: row.get(column_at(9))?,
        last_modified: row.get(column_at(10))?,
    })
}

pub(crate) fn upsert_playlist(
    transaction: &Transaction,
    playlist: &Playlist,
) -> Result<(), StoreError> {
    transaction
        .prepare_cached(
            "INSERT INTO playlists (uuid, title, description, image, duration,
                number_of_tracks, number_of_videos, creator_id, creator_name,
                is_public, last_modified)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT (uuid) DO UPDATE SET
                title = excluded.title, description = excluded.description,
                image = excluded.image, duration = excluded.duration,
                number_of_tracks = excluded.number_of_tracks,
                number_of_videos = excluded.number_of_videos,
                creator_id = excluded.creator_id, creator_name = excluded.creator_name,
                is_public = excluded.is_public,
                etag = CASE WHEN last_modified = excluded.last_modified THEN etag END,
                last_modified = excluded.last_modified",
        )?
        .execute(params![
            playlist.uuid,
            playlist.title,
            playlist.description,
            playlist.image,
            playlist.duration,
            playlist.number_of_tracks,
            playlist.number_of_videos,
            playlist.creator_id.map(|id| id as i64),
            playlist.creator_name,
            playlist.is_public,
            playlist.last_modified,
        ])?;
    Ok(())
}

impl LibraryStore {
    pub fn playlist(&self, uuid: &str) -> Result<Option<Playlist>, StoreError> {
        let sql = format!("SELECT {PLAYLIST_COLUMNS} FROM playlists p WHERE p.uuid = ?1");
        Ok(self
            .lock()
            .query_row(&sql, params![uuid], |row| read_playlist(row, 0))
            .optional()?)
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>, StoreError> {
        let connection = self.lock();
        let sql = format!(
            "SELECT {PLAYLIST_COLUMNS} FROM playlists p ORDER BY p.last_modified DESC, p.uuid"
        );
        let mut statement = connection.prepare_cached(&sql)?;
        let rows = statement.query_map([], |row| read_playlist(row, 0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn save_playlist(&self, playlist: &Playlist) -> Result<(), StoreError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        upsert_playlist(&transaction, playlist)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn playlist_etag(&self, uuid: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .lock()
            .query_row(
                "SELECT etag FROM playlists WHERE uuid = ?1",
                params![uuid],
                |row| row.get(0),
            )
            .optional()?
            .flatten())
    }

    pub fn set_playlist_etag(&self, uuid: &str, etag: Option<&str>) -> Result<(), StoreError> {
        self.lock().execute(
            "UPDATE playlists SET etag = ?2 WHERE uuid = ?1",
            params![uuid, etag],
        )?;
        Ok(())
    }
}
