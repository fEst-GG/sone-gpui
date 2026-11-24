use std::collections::HashSet;

use rusqlite::{params, OptionalExtension, Row};

use crate::{LibraryStore, StoreError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OfflineState {
    Queued,
    Downloading,
    Ready,
    Failed,
    Unavailable,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Normalization {
    pub track_replay_gain: Option<f64>,
    pub track_peak_amplitude: Option<f64>,
    pub album_replay_gain: Option<f64>,
    pub album_peak_amplitude: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OfflineMedia {
    pub size_bytes: u64,
    pub quality: String,
    pub codec: Option<String>,
    pub bit_depth: Option<u32>,
    pub sample_rate: Option<u32>,
    pub normalization: Normalization,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartialFile {
    pub file_id: String,
    pub fingerprint: String,
    pub segment_sizes: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OfflineTrack {
    pub track_id: u64,
    pub state: OfflineState,
    pub attempts: u32,
    pub error: Option<String>,
    pub file_id: Option<String>,
    pub partial_file: Option<PartialFile>,
    pub media: OfflineMedia,
}

const TRACK_COLUMNS: &str = "track_id, state, attempts, error, file_id, fingerprint,
    segment_sizes, size_bytes, quality, codec, bit_depth, sample_rate, track_replay_gain,
    track_peak_amplitude, album_replay_gain, album_peak_amplitude";

impl OfflineState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::Unavailable => "unavailable",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "downloading" => Self::Downloading,
            "ready" => Self::Ready,
            "failed" => Self::Failed,
            "unavailable" => Self::Unavailable,
            _ => Self::Queued,
        }
    }
}

fn read_track(row: &Row) -> rusqlite::Result<OfflineTrack> {
    let file_id: Option<String> = row.get(4)?;
    let fingerprint: Option<String> = row.get(5)?;
    let segment_sizes: String = row.get(6)?;
    let partial_file = file_id
        .clone()
        .zip(fingerprint)
        .map(|(file_id, fingerprint)| PartialFile {
            file_id,
            fingerprint,
            segment_sizes: serde_json::from_str(&segment_sizes).unwrap_or_default(),
        });
    Ok(OfflineTrack {
        track_id: row.get::<_, i64>(0)? as u64,
        state: OfflineState::parse(&row.get::<_, String>(1)?),
        attempts: row.get(2)?,
        error: row.get(3)?,
        file_id,
        partial_file,
        media: OfflineMedia {
            size_bytes: row.get::<_, i64>(7)? as u64,
            quality: row.get::<_, Option<String>>(8)?.unwrap_or_default(),
            codec: row.get(9)?,
            bit_depth: row.get(10)?,
            sample_rate: row.get(11)?,
            normalization: Normalization {
                track_replay_gain: row.get(12)?,
                track_peak_amplitude: row.get(13)?,
                album_replay_gain: row.get(14)?,
                album_peak_amplitude: row.get(15)?,
            },
        },
    })
}

impl LibraryStore {
    pub fn offline_tracks(&self) -> Result<Vec<OfflineTrack>, StoreError> {
        let connection = self.lock();
        let sql = format!("SELECT {TRACK_COLUMNS} FROM offline_tracks ORDER BY queue_position");
        let mut statement = connection.prepare_cached(&sql)?;
        let rows = statement.query_map([], read_track)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn offline_track(&self, track_id: u64) -> Result<Option<OfflineTrack>, StoreError> {
        let sql = format!("SELECT {TRACK_COLUMNS} FROM offline_tracks WHERE track_id = ?1");
        Ok(self
            .lock()
            .query_row(&sql, params![track_id as i64], read_track)
            .optional()?)
    }

    pub fn offline_file_ids(&self) -> Result<HashSet<String>, StoreError> {
        let connection = self.lock();
        let mut statement = connection
            .prepare_cached("SELECT file_id FROM offline_tracks WHERE file_id IS NOT NULL")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn claim_offline_track(&self, now_secs: u64) -> Result<Option<OfflineTrack>, StoreError> {
        let sql = format!(
            "UPDATE offline_tracks SET state = 'downloading'
             WHERE track_id = (
                SELECT track_id FROM offline_tracks
                WHERE state = 'queued'
                   OR (state IN ('failed', 'unavailable') AND retry_at_secs <= ?1)
                ORDER BY state != 'queued', queue_position LIMIT 1)
             RETURNING {TRACK_COLUMNS}"
        );
        Ok(self
            .lock()
            .query_row(&sql, params![now_secs as i64], read_track)
            .optional()?)
    }

    pub fn next_offline_retry_at_secs(&self) -> Result<Option<u64>, StoreError> {
        Ok(self.lock().query_row(
            "SELECT MIN(retry_at_secs) FROM offline_tracks
             WHERE state IN ('failed', 'unavailable')",
            [],
            |row| Ok(row.get::<_, Option<i64>>(0)?.map(|secs| secs as u64)),
        )?)
    }

    pub fn save_partial_file(&self, track_id: u64, file: &PartialFile) -> Result<bool, StoreError> {
        let segment_sizes = serde_json::json!(file.segment_sizes).to_string();
        let changed_count = self.lock().execute(
            "UPDATE offline_tracks SET file_id = ?2, fingerprint = ?3, segment_sizes = ?4
             WHERE track_id = ?1 AND state = 'downloading'",
            params![
                track_id as i64,
                file.file_id,
                file.fingerprint,
                segment_sizes
            ],
        )?;
        Ok(changed_count > 0)
    }

    pub fn finish_offline_track(
        &self,
        track_id: u64,
        file_id: &str,
        media: &OfflineMedia,
        now_secs: u64,
    ) -> Result<bool, StoreError> {
        let changed_count = self.lock().execute(
            "UPDATE offline_tracks SET state = 'ready', error = NULL, attempts = 0,
                fingerprint = NULL, segment_sizes = '[]', size_bytes = ?3, quality = ?4,
                codec = ?5, bit_depth = ?6, sample_rate = ?7, track_replay_gain = ?8,
                track_peak_amplitude = ?9, album_replay_gain = ?10,
                album_peak_amplitude = ?11, downloaded_at_secs = ?12
             WHERE track_id = ?1 AND file_id = ?2 AND state = 'downloading'",
            params![
                track_id as i64,
                file_id,
                media.size_bytes as i64,
                media.quality,
                media.codec,
                media.bit_depth,
                media.sample_rate,
                media.normalization.track_replay_gain,
                media.normalization.track_peak_amplitude,
                media.normalization.album_replay_gain,
                media.normalization.album_peak_amplitude,
                now_secs as i64
            ],
        )?;
        Ok(changed_count > 0)
    }

    pub fn fail_offline_track(
        &self,
        track_id: u64,
        state: OfflineState,
        error: &str,
        retry_at_secs: u64,
    ) -> Result<(), StoreError> {
        self.lock().execute(
            "UPDATE offline_tracks SET state = ?2, error = ?3, retry_at_secs = ?4,
                attempts = attempts + 1
             WHERE track_id = ?1 AND state = 'downloading'",
            params![track_id as i64, state.as_str(), error, retry_at_secs as i64],
        )?;
        Ok(())
    }

    pub fn requeue_offline_track(&self, track_id: u64) -> Result<(), StoreError> {
        self.lock().execute(
            "UPDATE offline_tracks SET state = 'queued'
             WHERE track_id = ?1 AND state = 'downloading'",
            params![track_id as i64],
        )?;
        Ok(())
    }

    pub fn requeue_interrupted_tracks(&self) -> Result<(), StoreError> {
        self.lock().execute(
            "UPDATE offline_tracks SET state = 'queued' WHERE state = 'downloading'",
            [],
        )?;
        Ok(())
    }

    pub fn discard_offline_file(&self, track_id: u64, file_id: &str) -> Result<bool, StoreError> {
        let changed_count = self.lock().execute(
            "UPDATE offline_tracks SET state = 'queued', file_id = NULL, fingerprint = NULL,
                segment_sizes = '[]', size_bytes = 0
             WHERE track_id = ?1 AND file_id = ?2 AND state = 'ready'",
            params![track_id as i64, file_id],
        )?;
        Ok(changed_count > 0)
    }
}
