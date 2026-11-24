use rusqlite::params;

use crate::{LibraryStore, StoreError};

#[derive(Debug, Clone, PartialEq)]
pub struct OfflinePlay {
    pub track_id: u64,
    pub source_id: Option<String>,
    pub quality: Option<String>,
    pub started_at_secs: u64,
    pub ended_at_secs: u64,
    pub end_position_secs: f64,
}

impl LibraryStore {
    pub fn record_offline_play(&self, play: &OfflinePlay) -> Result<(), StoreError> {
        self.lock().execute(
            "INSERT INTO offline_plays (track_id, source_id, quality, started_at_secs,
                ended_at_secs, end_position_secs)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                play.track_id as i64,
                play.source_id,
                play.quality,
                play.started_at_secs as i64,
                play.ended_at_secs as i64,
                play.end_position_secs
            ],
        )?;
        Ok(())
    }

    pub fn offline_plays(&self) -> Result<Vec<OfflinePlay>, StoreError> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(
            "SELECT track_id, source_id, quality, started_at_secs, ended_at_secs,
                end_position_secs
             FROM offline_plays ORDER BY id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(OfflinePlay {
                track_id: row.get::<_, i64>(0)? as u64,
                source_id: row.get(1)?,
                quality: row.get(2)?,
                started_at_secs: row.get::<_, i64>(3)? as u64,
                ended_at_secs: row.get::<_, i64>(4)? as u64,
                end_position_secs: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}
