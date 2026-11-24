//! Reports completed plays to TIDAL's Event Producer so they appear in the
//! user's TIDAL Recently Played. On by default; users can disable it in
//! Settings. Hooks the same playback lifecycle as the scrobble manager and
//! emits one `playback_session` event per play that meets the listen
//! threshold. Private, undocumented endpoint — the same posture as SONE's
//! existing streaming calls; best-effort, may not surface.

mod event;
mod queue;
mod uplink;

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::runtime::Handle;
use tokio::sync::Mutex;

use sone_core::crypto::Crypto;
use event::{SessionEvent, SourceType};
use queue::ReportQueue;
use uplink::Uplink;
pub use uplink::TokenSource;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Actual stream attributes captured at resolve time, consumed at track start.
#[derive(Clone)]
pub struct StreamMeta {
    pub actual_product_id: Option<u64>,
    pub quality: String,
    pub audio_mode: String,
    pub presentation: String,
    pub at_ms: i64,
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
struct PlaySession {
    session_id: String,
    requested_product_id: u64,
    duration_secs: u32,
    meta: StreamMeta,
    source: Option<(SourceType, String)>,
    started_at_ms: i64,
    accumulated_secs: f64,
    last_resumed_at: Option<Instant>,
    reported: bool,
}

impl PlaySession {
    fn new(
        track_id: u64,
        duration_secs: u32,
        meta: StreamMeta,
        source: Option<(SourceType, String)>,
    ) -> Self {
        Self {
            session_id: uuid::Uuid::new_v4().to_string(),
            requested_product_id: track_id,
            duration_secs,
            meta,
            source,
            started_at_ms: now_ms(),
            accumulated_secs: 0.0,
            last_resumed_at: Some(Instant::now()),
            reported: false,
        }
    }

    fn elapsed(&self) -> f64 {
        self.accumulated_secs
            + self
                .last_resumed_at
                .map(|t| t.elapsed().as_secs_f64())
                .unwrap_or(0.0)
    }

    fn pause(&mut self) {
        if let Some(t) = self.last_resumed_at.take() {
            self.accumulated_secs += t.elapsed().as_secs_f64();
        }
    }

    fn resume(&mut self) {
        if self.last_resumed_at.is_none() {
            self.last_resumed_at = Some(Instant::now());
        }
    }

    fn on_seek(&mut self) {
        // Fold live time; restart the timer only if currently playing.
        if let Some(t) = self.last_resumed_at.take() {
            self.accumulated_secs += t.elapsed().as_secs_f64();
            self.last_resumed_at = Some(Instant::now());
        }
    }

    /// TIDAL's own rule: a play over 30 seconds counts as a stream.
    fn meets_threshold(&self) -> bool {
        self.elapsed() >= 30.0
    }

    fn to_event(&self, natural_end: bool) -> SessionEvent {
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
            end_ts_ms: now_ms(),
            end_asset_pos: end_pos,
        }
    }
}

pub struct TidalReporter {
    enabled: AtomicBool,
    runtime: Handle,
    current: Mutex<Option<PlaySession>>,
    pending_meta: Mutex<HashMap<u64, StreamMeta>>,
    uplink: Arc<Uplink>,
}

impl TidalReporter {
    pub fn new(
        tokens: Arc<dyn TokenSource>,
        runtime: Handle,
        crypto: Arc<Crypto>,
        config_dir: &Path,
        http: sone_net::proxy_http::ProxiedHttp,
        enabled: bool,
    ) -> Self {
        let queue = ReportQueue::new(&config_dir.join("tidal_report_queue.bin"), crypto);
        Self {
            enabled: AtomicBool::new(enabled),
            runtime,
            current: Mutex::new(None),
            pending_meta: Mutex::new(HashMap::new()),
            uplink: Arc::new(Uplink {
                tokens,
                queue,
                http,
            }),
        }
    }

    fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    pub async fn queue_size(&self) -> usize {
        self.uplink.queue.len().await
    }

    // --- Stream metadata ---------------------------------------------------

    /// Record the actual served attributes for a track, keyed by id, to attach
    /// when it becomes current. Called from the stream resolver.
    pub async fn note_stream_resolved(&self, track_id: u64, meta: StreamMeta) {
        if !self.enabled() {
            return;
        }
        let mut pm = self.pending_meta.lock().await;
        pm.insert(track_id, meta);
        if pm.len() > 16 {
            if let Some(oldest) = pm.iter().min_by_key(|(_, m)| m.at_ms).map(|(&k, _)| k) {
                pm.remove(&oldest);
            }
        }
    }

    // --- Lifecycle ---------------------------------------------------------

    pub async fn on_track_started(
        &self,
        track_id: Option<u64>,
        duration_secs: u32,
        source: Option<(String, String)>,
    ) {
        if !self.enabled() {
            log::debug!("tidal-report: track {track_id:?} started, but reporting is OFF");
            return;
        }
        // Dispatch the displaced track (manual skip case; natural end / gapless
        // already fired via try_finish and left `reported` set).
        let prev = {
            let mut cur = self.current.lock().await;
            match cur.take() {
                Some(s) => self.close_for_report(s, false, "displaced"),
                None => None,
            }
        };
        if let Some(ev) = prev {
            self.dispatch(ev);
        }

        let Some(tid) = track_id else {
            *self.current.lock().await = None;
            return;
        };
        let meta = self
            .pending_meta
            .lock()
            .await
            .remove(&tid)
            .unwrap_or_default();
        let src = event::resolve_source(
            source.as_ref().map(|(t, id)| (t.as_str(), id.as_str())),
            tid,
        );
        log::debug!(
            "tidal-report: now tracking track={tid} dur={duration_secs}s source={}/{}",
            src.0.as_tidal(),
            src.1
        );
        *self.current.lock().await = Some(PlaySession::new(tid, duration_secs, meta, Some(src)));
    }

    /// Decide whether a closed session should be reported, logging the reason.
    fn close_for_report(
        &self,
        s: PlaySession,
        natural_end: bool,
        ctx: &str,
    ) -> Option<SessionEvent> {
        if s.reported {
            return None;
        }
        if !s.meets_threshold() {
            log::debug!(
                "tidal-report: NOT reporting track={} ({ctx}): played {:.0}s — under the 30s threshold",
                s.requested_product_id,
                s.elapsed()
            );
            return None;
        }
        Some(s.to_event(natural_end))
    }

    pub async fn on_pause(&self) {
        if !self.enabled() {
            return;
        }
        if let Some(s) = self.current.lock().await.as_mut() {
            s.pause();
        }
    }

    pub async fn on_resume(&self) {
        if !self.enabled() {
            return;
        }
        if let Some(s) = self.current.lock().await.as_mut() {
            s.resume();
        }
    }

    pub async fn on_seek(&self) {
        if !self.enabled() {
            return;
        }
        if let Some(s) = self.current.lock().await.as_mut() {
            s.on_seek();
        }
    }

    /// Natural end / gapless advance: dispatch but keep the session (guard against
    /// a duplicate stale EOS), marking it reported so nothing re-sends it.
    pub async fn try_finish(&self) {
        if !self.enabled() {
            return;
        }
        let ev = {
            let mut cur = self.current.lock().await;
            match cur.as_mut() {
                Some(s) if s.reported => None,
                Some(s) if !s.meets_threshold() => {
                    log::debug!(
                        "tidal-report: NOT reporting track={} (finished): played {:.0}s — under the 30s threshold",
                        s.requested_product_id,
                        s.elapsed()
                    );
                    None
                }
                Some(s) => {
                    s.reported = true;
                    Some(s.to_event(true))
                }
                None => None,
            }
        };
        if let Some(ev) = ev {
            self.dispatch(ev);
        }
    }

    pub async fn on_track_stopped(&self) {
        if !self.enabled() {
            return;
        }
        let ev = {
            let mut cur = self.current.lock().await;
            match cur.take() {
                Some(s) => self.close_for_report(s, false, "stopped"),
                None => None,
            }
        };
        if let Some(ev) = ev {
            self.dispatch(ev);
        }
    }

    /// Opt-out: drop the in-flight session and staged stream metadata. Without
    /// this the live session keeps ticking while disabled, and the next enable
    /// would report a play the user opted out of, aged by the whole gap.
    /// The offline outbox survives — those plays were captured while opted in.
    pub async fn clear_session(&self) {
        *self.current.lock().await = None;
        self.pending_meta.lock().await.clear();
    }

    /// Logout: drop everything pending.
    pub async fn clear(&self) {
        self.clear_session().await;
        self.uplink.queue.clear().await;
    }

    /// Shutdown: send the in-flight session synchronously (short timeout) and
    /// persist the queue.
    pub async fn flush(&self) {
        if self.enabled() {
            let ev = {
                let mut cur = self.current.lock().await;
                cur.take()
                    .filter(|s| !s.reported && s.meets_threshold())
                    .map(|s| s.to_event(false))
            };
            if let Some(ev) = ev {
                if let Some(body) = self.uplink.build_body(&ev).await {
                    let _ = tokio::time::timeout(
                        Duration::from_secs(2),
                        self.uplink.post_events(vec![(body, 0)]),
                    )
                    .await;
                }
            }
        }
        self.uplink.queue.flush().await;
    }

    /// Startup / on-enable: flush the offline outbox.
    pub async fn drain_queue(&self) {
        if !self.enabled() {
            return;
        }
        let mut remaining = self.uplink.queue.len().await;
        while remaining > 0 {
            let batch = self.uplink.queue.take_batch(event::MAX_BATCH).await;
            if batch.is_empty() {
                break;
            }
            let took = batch.len();
            self.uplink.post_events(batch).await;
            remaining = remaining.saturating_sub(took);
        }
    }

    /// Build and send entirely in the background. Nothing here may await the
    /// TIDAL client lock on the caller's path: lifecycle hooks are fire-and-
    /// forget commands that Tauri runs concurrently, and a caller stalled on
    /// that lock lets two rapid track starts install their sessions out of
    /// order.
    fn dispatch(&self, ev: SessionEvent) {
        log::debug!(
            "tidal-report: reporting play track={} source={}",
            ev.requested_product_id,
            ev.source
                .as_ref()
                .map(|(t, id)| format!("{}/{}", t.as_tidal(), id))
                .unwrap_or_else(|| "<none>".into())
        );
        let uplink = self.uplink.clone();
        self.runtime.spawn(async move {
            let Some(body) = uplink.build_body(&ev).await else {
                log::warn!(
                    "tidal-report: no TIDAL token — cannot report track={}",
                    ev.requested_product_id
                );
                return;
            };
            uplink.post_events(vec![(body, 0)]).await;
        });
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
