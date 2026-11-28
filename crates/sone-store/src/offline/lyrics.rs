use rusqlite::{params, OptionalExtension};
use serde_json::Value;
use tidal_client::tidal_api::FavoriteKind;

use crate::{LibraryStore, StoreError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredLyrics {
    pub provider: Option<String>,
    pub text: Option<String>,
    pub synced_text: Option<String>,
    pub is_right_to_left: bool,
}

impl StoredLyrics {
    pub fn is_empty(&self) -> bool {
        let is_blank = |text: &Option<String>| text.as_deref().is_none_or(str::is_empty);
        is_blank(&self.text) && is_blank(&self.synced_text)
    }
}

impl LibraryStore {
    pub fn save_offline_lyrics(
        &self,
        track_id: u64,
        lyrics: &StoredLyrics,
        now_secs: u64,
    ) -> Result<bool, StoreError> {
        let changed_count = self.lock().execute(
            "INSERT INTO offline_lyrics
                (track_id, provider, text, synced_text, is_right_to_left, stored_at_secs)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6
             WHERE EXISTS (SELECT 1 FROM offline_tracks WHERE track_id = ?1)
             ON CONFLICT (track_id) DO UPDATE SET
                provider = excluded.provider, text = excluded.text, synced_text = excluded.synced_text,
                is_right_to_left = excluded.is_right_to_left,
                stored_at_secs = excluded.stored_at_secs",
            params![
                track_id as i64,
                lyrics.provider,
                lyrics.text,
                lyrics.synced_text,
                lyrics.is_right_to_left,
                now_secs as i64
            ],
        )?;
        Ok(changed_count > 0)
    }

    pub fn offline_lyrics(&self, track_id: u64) -> Result<Option<StoredLyrics>, StoreError> {
        Ok(self
            .lock()
            .query_row(
                "SELECT provider, text, synced_text, is_right_to_left
                 FROM offline_lyrics WHERE track_id = ?1",
                params![track_id as i64],
                |row| {
                    Ok(StoredLyrics {
                        provider: row.get(0)?,
                        text: row.get(1)?,
                        synced_text: row.get(2)?,
                        is_right_to_left: row.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn offline_tracks_without_lyrics(&self) -> Result<Vec<u64>, StoreError> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT track_id FROM offline_tracks
             WHERE state = 'ready'
               AND track_id NOT IN (SELECT track_id FROM offline_lyrics)
             ORDER BY queue_position",
        )?;
        let ids = statement
            .query_map([], |row| row.get::<_, i64>(0).map(|id| id as u64))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    pub fn offline_track_item(&self, track_id: u64) -> Result<Option<Value>, StoreError> {
        let connection = self.lock();
        let text: Option<String> = connection
            .query_row(
                &format!(
                    "SELECT item FROM offline_collection_items
                     WHERE track_id = ?1 AND NOT is_video
                     UNION ALL
                     SELECT item FROM favorites
                     WHERE kind = '{}' AND CAST(item_id AS INTEGER) = ?1
                     LIMIT 1",
                    FavoriteKind::Track.as_str()
                ),
                params![track_id as i64],
                |row| row.get(0),
            )
            .optional()?;
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
    }
}
