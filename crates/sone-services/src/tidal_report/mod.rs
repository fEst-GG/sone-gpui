//! Reports completed plays to TIDAL's Event Producer so they appear in the
//! user's TIDAL Recently Played. On by default; users can disable it in
//! Settings. Hooks the same playback lifecycle as the scrobble manager and
//! emits one `playback_session` event per play that meets the listen
//! threshold. Private, undocumented endpoint — the same posture as SONE's
//! existing streaming calls; best-effort, may not surface.

mod clock;
mod event;
mod outbox;
mod queue;
mod session;
mod uplink;

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::runtime::Handle;
use tokio::sync::Mutex;

pub use clock::{Clock, SystemClock};
use event::SessionEvent;
pub use event::SourceType;
pub use outbox::{OutboxPlay, OutboxProgress, PlayOutbox, StoredPlay};
use queue::ReportQueue;
use session::PlaySession;
pub use session::StreamMeta;
use sone_core::crypto::Crypto;
pub use uplink::TokenSource;
use uplink::Uplink;

const CHECKPOINT_INTERVAL: Duration = Duration::from_secs(10);
const MIN_PLAYED_SECS: f64 = 30.0;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub struct TidalReporter {
    enabled: AtomicBool,
    runtime: Handle,
    current: Mutex<Option<PlaySession>>,
    pending_meta: Mutex<HashMap<u64, StreamMeta>>,
    uplink: Arc<Uplink>,
    clock: Arc<dyn Clock>,
    outbox: Option<Arc<dyn PlayOutbox>>,
    drain_gate: Mutex<()>,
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
            clock: Arc::new(SystemClock),
            outbox: None,
            drain_gate: Mutex::new(()),
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    pub fn with_outbox(mut self, outbox: Arc<dyn PlayOutbox>) -> Self {
        self.outbox = Some(outbox);
        self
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
        self.begin_play(track_id, duration_secs, source, false)
            .await;
    }

    pub async fn on_offline_track_started(
        &self,
        track_id: Option<u64>,
        duration_secs: u32,
        source: Option<(String, String)>,
    ) {
        self.begin_play(track_id, duration_secs, source, true).await;
    }

    async fn begin_play(
        &self,
        track_id: Option<u64>,
        duration_secs: u32,
        source: Option<(String, String)>,
        is_offline: bool,
    ) {
        if !self.enabled() {
            log::debug!("tidal-report: track {track_id:?} started, but reporting is OFF");
            return;
        }
        // Close the displaced track (manual skip case; natural end / gapless
        // already fired via try_finish and left `reported` set).
        let mut current = self.current.lock().await;
        if let Some(s) = current.take() {
            self.close_session(s, false, "displaced");
        }

        let Some(tid) = track_id else {
            return;
        };
        let meta = self
            .pending_meta
            .lock()
            .await
            .remove(&tid)
            .unwrap_or_default();
        if meta.is_preview() {
            log::debug!(
                "tidal-report: NOT tracking track={tid}: served as {}",
                meta.presentation
            );
            return;
        }
        let src = event::resolve_source(
            source.as_ref().map(|(t, id)| (t.as_str(), id.as_str())),
            tid,
        );
        log::debug!(
            "tidal-report: now tracking track={tid} dur={duration_secs}s source={}/{}",
            src.0.as_tidal(),
            src.1
        );
        let mut session = PlaySession::new(tid, duration_secs, meta, Some(src), self.clock.clone());
        if let Some(outbox) = self.outbox.as_ref().filter(|_| is_offline) {
            session.outbox_row = outbox.begin(&session.to_outbox_play());
        }
        *current = Some(session);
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

    fn close_session(&self, s: PlaySession, natural_end: bool, ctx: &str) {
        let Some(row) = s.outbox_row else {
            if let Some(ev) = self.close_for_report(s, natural_end, ctx) {
                self.dispatch(ev);
            }
            return;
        };
        if s.reported {
            return;
        }
        self.settle_row(&s, row, natural_end);
    }

    fn settle_row(&self, s: &PlaySession, row: u64, natural_end: bool) {
        let Some(outbox) = &self.outbox else {
            return;
        };
        if s.meets_threshold() {
            outbox.update(row, &s.to_progress(natural_end));
        } else {
            outbox.discard(row);
        }
    }

    fn write_progress(&self, s: &mut PlaySession) {
        let (Some(outbox), Some(row)) = (&self.outbox, s.outbox_row.filter(|_| !s.reported)) else {
            return;
        };
        outbox.update(row, &s.to_progress(false));
        s.last_written_at = self.clock.now();
    }

    pub async fn on_pause(&self) {
        if !self.enabled() {
            return;
        }
        if let Some(s) = self.current.lock().await.as_mut() {
            s.pause();
            self.write_progress(s);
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
            self.write_progress(s);
        }
    }

    pub async fn checkpoint(&self) {
        if !self.enabled() {
            return;
        }
        if let Some(s) = self.current.lock().await.as_mut() {
            let since_write = self
                .clock
                .now()
                .saturating_duration_since(s.last_written_at);
            if since_write >= CHECKPOINT_INTERVAL {
                self.write_progress(s);
            }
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
                    if let Some(row) = s.outbox_row.take() {
                        if let Some(outbox) = &self.outbox {
                            outbox.discard(row);
                        }
                    }
                    None
                }
                Some(s) => {
                    s.reported = true;
                    match s.outbox_row {
                        Some(row) => {
                            self.settle_row(s, row, true);
                            None
                        }
                        None => Some(s.to_event(true)),
                    }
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
        let mut current = self.current.lock().await;
        if let Some(s) = current.take() {
            self.close_session(s, false, "stopped");
        }
    }

    /// Opt-out: drop the in-flight session and staged stream metadata. Without
    /// this the live session keeps ticking while disabled, and the next enable
    /// would report a play the user opted out of, aged by the whole gap.
    /// The offline outbox survives — those plays were captured while opted in.
    pub async fn clear_session(&self) {
        let current = self.current.lock().await.take();
        let open_row = current.filter(|s| !s.reported).and_then(|s| s.outbox_row);
        if let (Some(outbox), Some(row)) = (&self.outbox, open_row) {
            outbox.discard(row);
        }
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
            let current = self.current.lock().await.take();
            let ev = match current {
                Some(s) if s.outbox_row.is_some() => {
                    self.close_session(s, false, "shutdown");
                    None
                }
                Some(s) => Some(s)
                    .filter(|s| !s.reported && s.meets_threshold())
                    .map(|s| s.to_event(false)),
                None => None,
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
        let Some((access_token, _)) = self.uplink.tokens.token_snapshot().await else {
            return;
        };
        let user_id = event::parse_claims(&access_token).uid;
        let mut remaining = self.uplink.queue.len().await;
        while remaining > 0 {
            let batch = self
                .uplink
                .queue
                .take_batch(event::MAX_BATCH, user_id)
                .await;
            if batch.is_empty() {
                break;
            }
            let took = batch.len();
            self.uplink.post_events(batch).await;
            remaining = remaining.saturating_sub(took);
        }
    }

    pub async fn drain_outbox(&self) {
        let Some(outbox) = self.outbox.clone().filter(|_| self.enabled()) else {
            return;
        };
        let _gate = self.drain_gate.lock().await;
        let Some((access_token, _)) = self.uplink.tokens.token_snapshot().await else {
            return;
        };
        let user_id = event::parse_claims(&access_token).uid;
        let pending = {
            let current = self.current.lock().await;
            outbox.list_pending(current.as_ref().and_then(|s| s.outbox_row), user_id)
        };
        for stored in pending {
            if stored.progress.played_secs >= MIN_PLAYED_SECS {
                match self.uplink.build_body(&stored.to_event()).await {
                    Some(body) => self.uplink.post_events(vec![(body, 0)]).await,
                    None => {
                        log::warn!(
                            "tidal-report: no TIDAL token — keeping track={}",
                            stored.play.track_id
                        );
                        continue;
                    }
                }
            }
            outbox.discard(stored.row);
        }
    }

    /// Build and send entirely in the background. Nothing here may await the
    /// TIDAL client lock on the caller's path: lifecycle hooks are fire-and-
    /// forget calls that run concurrently, and a caller stalled on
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
mod tests;
