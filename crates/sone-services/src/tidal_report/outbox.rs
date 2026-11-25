use super::event::SourceType;

#[derive(Clone, Debug, PartialEq)]
pub struct OutboxPlay {
    pub session_id: String,
    pub track_id: u64,
    pub actual_track_id: Option<u64>,
    pub source: Option<(SourceType, String)>,
    pub quality: String,
    pub audio_mode: String,
    pub presentation: String,
    pub duration_secs: u32,
    pub started_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutboxProgress {
    pub played_secs: f64,
    pub end_position_secs: f64,
    pub ended_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredPlay {
    pub row: u64,
    pub play: OutboxPlay,
    pub progress: OutboxProgress,
}

pub trait PlayOutbox: Send + Sync {
    fn begin(&self, play: &OutboxPlay) -> Option<u64>;
    fn update(&self, row: u64, progress: &OutboxProgress);
    fn discard(&self, row: u64);
    fn list_pending(&self, except_row: Option<u64>, user_id: Option<u64>) -> Vec<StoredPlay>;
}
