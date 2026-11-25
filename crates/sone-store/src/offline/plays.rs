use rusqlite::params;

use crate::{LibraryStore, StoreError};

#[derive(Debug, Clone, PartialEq)]
pub struct OfflinePlay {
    pub session_id: String,
    pub track_id: u64,
    pub actual_track_id: Option<u64>,
    pub source_type: Option<String>,
    pub source_id: Option<String>,
    pub quality: String,
    pub audio_mode: String,
    pub presentation: String,
    pub duration_secs: u32,
    pub started_at_secs: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayProgress {
    pub played_secs: f64,
    pub end_position_secs: f64,
    pub ended_at_secs: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredOfflinePlay {
    pub id: u64,
    pub play: OfflinePlay,
    pub progress: PlayProgress,
}

impl LibraryStore {
    pub fn begin_offline_play(&self, play: &OfflinePlay) -> Result<u64, StoreError> {
        let connection = self.lock();
        connection.execute(
            "INSERT INTO offline_plays (session_id, track_id, actual_track_id, source_type,
                source_id, quality, audio_mode, presentation, duration_secs, started_at_secs,
                ended_at_secs, end_position_secs, played_secs)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10, 0, 0)",
            params![
                play.session_id,
                play.track_id as i64,
                play.actual_track_id.map(|id| id as i64),
                play.source_type,
                play.source_id,
                play.quality,
                play.audio_mode,
                play.presentation,
                play.duration_secs,
                play.started_at_secs as i64
            ],
        )?;
        Ok(connection.last_insert_rowid() as u64)
    }

    pub fn update_offline_play(&self, id: u64, progress: &PlayProgress) -> Result<(), StoreError> {
        self.lock().execute(
            "UPDATE offline_plays
             SET played_secs = ?2, end_position_secs = ?3, ended_at_secs = ?4
             WHERE id = ?1",
            params![
                id as i64,
                progress.played_secs,
                progress.end_position_secs,
                progress.ended_at_secs as i64
            ],
        )?;
        Ok(())
    }

    pub fn remove_offline_play(&self, id: u64) -> Result<(), StoreError> {
        self.lock()
            .execute("DELETE FROM offline_plays WHERE id = ?1", [id as i64])?;
        Ok(())
    }

    pub fn offline_plays(&self) -> Result<Vec<StoredOfflinePlay>, StoreError> {
        read_plays(&self.lock())
    }

    pub fn offline_play_count(&self) -> Result<u64, StoreError> {
        let count: i64 =
            self.lock()
                .query_row("SELECT COUNT(*) FROM offline_plays", [], |row| row.get(0))?;
        Ok(count as u64)
    }
}

fn read_plays(connection: &rusqlite::Connection) -> Result<Vec<StoredOfflinePlay>, StoreError> {
    let mut statement = connection.prepare(
        "SELECT id, session_id, track_id, actual_track_id, source_type, source_id,
            quality, audio_mode, presentation, duration_secs, started_at_secs,
            ended_at_secs, end_position_secs, played_secs
         FROM offline_plays ORDER BY id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(StoredOfflinePlay {
            id: row.get::<_, i64>(0)? as u64,
            play: OfflinePlay {
                session_id: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                track_id: row.get::<_, i64>(2)? as u64,
                actual_track_id: row.get::<_, Option<i64>>(3)?.map(|id| id as u64),
                source_type: row.get(4)?,
                source_id: row.get(5)?,
                quality: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                audio_mode: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
                presentation: row.get::<_, Option<String>>(8)?.unwrap_or_default(),
                duration_secs: row.get(9)?,
                started_at_secs: row.get::<_, i64>(10)? as u64,
            },
            progress: PlayProgress {
                ended_at_secs: row.get::<_, i64>(11)? as u64,
                end_position_secs: row.get(12)?,
                played_secs: row.get(13)?,
            },
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
