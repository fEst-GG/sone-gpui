use std::sync::Arc;
use std::time::Instant;

use super::event::{SessionEvent, SourceType};
use super::outbox::{OutboxPlay, OutboxProgress, StoredPlay};
use super::{Clock, MIN_PLAYED_SECS};

/// Actual stream attributes captured at resolve time, consumed at track start.
#[derive(Clone, Debug)]
pub struct StreamMeta {
    pub actual_product_id: Option<u64>,
    pub quality: String,
    pub audio_mode: String,
    pub presentation: String,
    pub at_ms: i64,
}

impl StreamMeta {
    pub(super) fn is_preview(&self) -> bool {
        self.presentation != "FULL"
    }
}

impl Default for StreamMeta {
    fn default() -> Self {
        Self {
            actual_product_id: None,
            quality: "LOSSLESS".into(),
            audio_mode: "STEREO".into(),
            presentation: "FULL".into(),
            at_ms: 0,
        }
    }
}

/// Live accounting for the currently-playing track.
pub(super) struct PlaySession {
    pub(super) session_id: String,
    pub(super) requested_product_id: u64,
    pub(super) duration_secs: u32,
    pub(super) meta: StreamMeta,
    pub(super) source: Option<(SourceType, String)>,
    pub(super) started_at_ms: i64,
    pub(super) accumulated_secs: f64,
    pub(super) last_resumed_at: Option<Instant>,
    pub(super) reported: bool,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) outbox_row: Option<u64>,
    pub(super) last_written_at: Instant,
}

impl PlaySession {
    pub(super) fn new(
        track_id: u64,
        duration_secs: u32,
        meta: StreamMeta,
        source: Option<(SourceType, String)>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let now = clock.now();
        Self {
            session_id: uuid::Uuid::new_v4().to_string(),
            requested_product_id: track_id,
            duration_secs,
            meta,
            source,
            started_at_ms: clock.now_ms(),
            accumulated_secs: 0.0,
            last_resumed_at: Some(now),
            reported: false,
            clock,
            outbox_row: None,
            last_written_at: now,
        }
    }

    pub(super) fn elapsed(&self) -> f64 {
        self.accumulated_secs + self.live_secs()
    }

    pub(super) fn pause(&mut self) {
        self.accumulated_secs += self.live_secs();
        self.last_resumed_at = None;
    }

    pub(super) fn live_secs(&self) -> f64 {
        self.last_resumed_at
            .map(|t| self.clock.now().saturating_duration_since(t).as_secs_f64())
            .unwrap_or(0.0)
    }

    pub(super) fn resume(&mut self) {
        if self.last_resumed_at.is_none() {
            self.last_resumed_at = Some(self.clock.now());
        }
    }

    pub(super) fn on_seek(&mut self) {
        // Fold live time; restart the timer only if currently playing.
        if self.last_resumed_at.is_some() {
            self.accumulated_secs += self.live_secs();
            self.last_resumed_at = Some(self.clock.now());
        }
    }

    /// TIDAL's own rule: a play over 30 seconds counts as a stream.
    pub(super) fn meets_threshold(&self) -> bool {
        self.elapsed() >= MIN_PLAYED_SECS
    }

    pub(super) fn to_event(&self, natural_end: bool) -> SessionEvent {
        let dur = self.duration_secs as f64;
        let end_pos = if natural_end {
            dur
        } else {
            self.elapsed().min(dur)
        };
        SessionEvent {
            session_id: self.session_id.clone(),
            requested_product_id: self.requested_product_id,
            actual_product_id: self
                .meta
                .actual_product_id
                .map(|i| i.to_string())
                .unwrap_or_else(|| self.requested_product_id.to_string()),
            quality: self.meta.quality.clone(),
            audio_mode: self.meta.audio_mode.clone(),
            presentation: self.meta.presentation.clone(),
            source: self.source.clone(),
            start_ts_ms: self.started_at_ms,
            end_ts_ms: self.clock.now_ms(),
            end_asset_pos: end_pos,
        }
    }

    pub(super) fn to_outbox_play(&self) -> OutboxPlay {
        OutboxPlay {
            session_id: self.session_id.clone(),
            track_id: self.requested_product_id,
            actual_track_id: self.meta.actual_product_id,
            source: self.source.clone(),
            quality: self.meta.quality.clone(),
            audio_mode: self.meta.audio_mode.clone(),
            presentation: self.meta.presentation.clone(),
            duration_secs: self.duration_secs,
            started_at_ms: self.started_at_ms,
        }
    }

    pub(super) fn to_progress(&self, natural_end: bool) -> OutboxProgress {
        let event = self.to_event(natural_end);
        OutboxProgress {
            played_secs: self.elapsed(),
            end_position_secs: event.end_asset_pos,
            ended_at_ms: event.end_ts_ms,
        }
    }
}

impl StoredPlay {
    pub(super) fn to_event(&self) -> SessionEvent {
        let play = &self.play;
        SessionEvent {
            session_id: play.session_id.clone(),
            requested_product_id: play.track_id,
            actual_product_id: play.actual_track_id.unwrap_or(play.track_id).to_string(),
            quality: play.quality.clone(),
            audio_mode: play.audio_mode.clone(),
            presentation: play.presentation.clone(),
            source: play.source.clone(),
            start_ts_ms: play.started_at_ms,
            end_ts_ms: self.progress.ended_at_ms,
            end_asset_pos: self.progress.end_position_secs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(duration_secs: u32, played_secs: f64) -> PlaySession {
        PlaySession {
            session_id: "s".into(),
            requested_product_id: 1,
            duration_secs,
            meta: StreamMeta::default(),
            source: None,
            started_at_ms: 0,
            accumulated_secs: played_secs,
            last_resumed_at: None, // elapsed() == accumulated_secs
            reported: false,
            clock: Arc::new(crate::tidal_report::SystemClock),
            outbox_row: None,
            last_written_at: Instant::now(),
        }
    }

    #[test]
    fn threshold_is_flat_30_seconds() {
        // TIDAL's rule: a play over 30 seconds counts, regardless of track length.
        assert!(session(200, 30.0).meets_threshold()); // exactly 30s
        assert!(session(200, 45.0).meets_threshold()); // 45s of a 3-min track (would fail the old 50% rule)
        assert!(session(1000, 30.0).meets_threshold()); // 30s of a long track
        assert!(!session(200, 29.0).meets_threshold()); // under 30s
        assert!(!session(25, 25.0).meets_threshold()); // 25s track played fully = 25s
    }

    #[test]
    fn end_position_clamps_and_natural_end_is_full() {
        // Overshoot clamps to duration on a manual close.
        let ev = session(200, 500.0).to_event(false);
        assert_eq!(ev.end_asset_pos, 200.0);
        // Natural end reports the full duration.
        let ev = session(200, 100.0).to_event(true);
        assert_eq!(ev.end_asset_pos, 200.0);
    }

    #[test]
    fn pause_excludes_paused_time_from_elapsed() {
        let mut s = session(200, 10.0);
        s.resume(); // start counting
        s.pause(); // fold live (~0s) back
        let e = s.elapsed();
        assert!((e - 10.0).abs() < 1.0, "elapsed drifted: {e}");
    }
}
