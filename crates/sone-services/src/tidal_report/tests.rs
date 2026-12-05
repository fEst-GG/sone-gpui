use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use sone_core::crypto::Crypto;
use sone_net::proxy_http::ProxiedHttp;
use tempfile::TempDir;
use tokio::runtime::Handle;

use super::{
    Clock, OutboxPlay, OutboxProgress, PlayOutbox, StoredPlay, StreamMeta, TidalReporter,
    TokenSource,
};

struct FakeClock {
    start: Instant,
    elapsed_millis: AtomicU64,
}

impl FakeClock {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            start: Instant::now(),
            elapsed_millis: AtomicU64::new(0),
        })
    }

    fn advance(&self, secs: u64) {
        self.elapsed_millis.fetch_add(secs * 1000, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Instant {
        self.start + Duration::from_millis(self.elapsed_millis.load(Ordering::SeqCst))
    }

    fn now_ms(&self) -> i64 {
        1_700_000_000_000 + self.elapsed_millis.load(Ordering::SeqCst) as i64
    }
}

#[derive(Clone)]
struct Row {
    id: u64,
    play: OutboxPlay,
    progress: OutboxProgress,
}

#[derive(Default)]
struct FakeOutbox {
    rows: Mutex<Vec<Row>>,
    next_id: AtomicU64,
}

impl FakeOutbox {
    fn rows(&self) -> Vec<Row> {
        self.rows.lock().unwrap().clone()
    }
}

impl PlayOutbox for FakeOutbox {
    fn begin(&self, play: &OutboxPlay) -> Option<u64> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let progress = OutboxProgress {
            played_secs: 0.,
            end_position_secs: 0.,
            ended_at_ms: play.started_at_ms,
        };
        let play = play.clone();
        self.rows.lock().unwrap().push(Row { id, play, progress });
        Some(id)
    }

    fn update(&self, row: u64, progress: &OutboxProgress) {
        let mut rows = self.rows.lock().unwrap();
        if let Some(found) = rows.iter_mut().find(|found| found.id == row) {
            found.progress = progress.clone();
        }
    }

    fn discard(&self, row: u64) {
        self.rows.lock().unwrap().retain(|found| found.id != row);
    }

    fn list_pending(&self, except_row: Option<u64>, _: Option<u64>) -> Vec<StoredPlay> {
        let rows = self.rows.lock().unwrap();
        rows.iter()
            .filter(|row| Some(row.id) != except_row)
            .map(|row| StoredPlay {
                row: row.id,
                play: row.play.clone(),
                progress: row.progress.clone(),
            })
            .collect()
    }
}

struct FakeTokens(bool);

#[async_trait]
impl TokenSource for FakeTokens {
    async fn token_snapshot(&self) -> Option<(String, String)> {
        self.0.then(|| ("a.b.c".to_string(), "client".to_string()))
    }

    async fn refresh_snapshot(&self) -> Option<(String, String)> {
        None
    }
}

struct Fixture {
    dir: TempDir,
    clock: Arc<FakeClock>,
    outbox: Arc<FakeOutbox>,
    reporter: TidalReporter,
}

fn make_reporter(
    dir: &TempDir,
    clock: &Arc<FakeClock>,
    outbox: &Arc<FakeOutbox>,
    has_token: bool,
) -> TidalReporter {
    TidalReporter::new(
        Arc::new(FakeTokens(has_token)),
        Handle::current(),
        Arc::new(Crypto::for_tests()),
        dir.path(),
        ProxiedHttp::blocked("tests send no requests"),
        true,
    )
    .with_clock(clock.clone())
    .with_outbox(outbox.clone())
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let clock = FakeClock::new();
    let outbox = Arc::new(FakeOutbox::default());
    let reporter = make_reporter(&dir, &clock, &outbox, true);
    Fixture {
        dir,
        clock,
        outbox,
        reporter,
    }
}

async fn settle() {
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
}

async fn sent_count(reporter: &TidalReporter) -> usize {
    settle().await;
    reporter.queue_size().await
}

#[tokio::test]
async fn a_live_play_is_reported_once() {
    let f = fixture();
    f.reporter.on_track_started(Some(7), 200, None).await;
    f.clock.advance(31);

    f.reporter.try_finish().await;
    f.reporter.on_track_stopped().await;

    assert_eq!(sent_count(&f.reporter).await, 1);
    assert!(f.outbox.rows().is_empty());
}

#[tokio::test]
async fn a_preview_stream_is_never_reported() {
    let f = fixture();
    let preview = StreamMeta {
        presentation: "PREVIEW".into(),
        ..StreamMeta::default()
    };
    f.reporter.note_stream_resolved(7, preview).await;
    f.reporter.on_track_started(Some(7), 200, None).await;
    f.clock.advance(31);

    f.reporter.try_finish().await;
    f.reporter.on_track_stopped().await;

    assert_eq!(sent_count(&f.reporter).await, 0);
}

#[tokio::test]
async fn a_live_play_under_thirty_seconds_is_not_reported() {
    let f = fixture();
    f.reporter.on_track_started(Some(7), 200, None).await;
    f.clock.advance(29);

    f.reporter.on_track_stopped().await;

    assert_eq!(sent_count(&f.reporter).await, 0);
}

#[tokio::test]
async fn an_offline_play_is_written_when_it_starts() {
    let f = fixture();

    f.reporter
        .on_offline_track_started(Some(7), 200, Some(("album".into(), "9".into())))
        .await;

    let rows = f.outbox.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].play.track_id, 7);
    assert_eq!(rows[0].play.duration_secs, 200);
    assert_eq!(
        rows[0].play.source.as_ref().map(|s| s.1.as_str()),
        Some("9")
    );
    assert_eq!(sent_count(&f.reporter).await, 0);
}

#[tokio::test]
async fn an_offline_play_is_sent_once_when_the_outbox_drains() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;
    f.clock.advance(40);
    f.reporter.on_track_stopped().await;
    assert_eq!(sent_count(&f.reporter).await, 0);

    f.reporter.drain_outbox().await;
    f.reporter.drain_outbox().await;

    assert_eq!(sent_count(&f.reporter).await, 1);
    assert!(f.outbox.rows().is_empty());
}

#[tokio::test]
async fn an_offline_play_under_thirty_seconds_is_dropped() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;
    f.clock.advance(20);

    f.reporter.on_track_stopped().await;
    f.reporter.drain_outbox().await;

    assert!(f.outbox.rows().is_empty());
    assert_eq!(sent_count(&f.reporter).await, 0);
}

#[tokio::test]
async fn paused_time_does_not_count_toward_an_offline_play() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;
    f.clock.advance(20);
    f.reporter.on_pause().await;
    f.clock.advance(100);
    f.reporter.on_resume().await;
    f.clock.advance(5);

    f.reporter.on_track_stopped().await;

    assert!(f.outbox.rows().is_empty());
}

#[tokio::test]
async fn a_play_cut_short_by_a_crash_keeps_its_progress() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;
    f.clock.advance(12);
    f.reporter.checkpoint().await;
    f.clock.advance(35);
    f.reporter.checkpoint().await;
    let saved = f.outbox.rows()[0].progress.clone();
    drop(f.reporter);

    let restarted = make_reporter(&f.dir, &f.clock, &f.outbox, true);
    restarted.drain_outbox().await;

    assert!(saved.played_secs >= 47.);
    assert_eq!(sent_count(&restarted).await, 1);
    assert!(f.outbox.rows().is_empty());
}

#[tokio::test]
async fn a_checkpoint_waits_ten_seconds_between_writes() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;

    f.clock.advance(5);
    f.reporter.checkpoint().await;
    let early = f.outbox.rows()[0].progress.played_secs;
    f.clock.advance(6);
    f.reporter.checkpoint().await;

    assert_eq!(early, 0.);
    assert_eq!(f.outbox.rows()[0].progress.played_secs, 11.);
}

#[tokio::test]
async fn the_play_in_progress_waits_for_its_end() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;
    f.clock.advance(40);
    f.reporter.checkpoint().await;

    f.reporter.drain_outbox().await;

    assert_eq!(f.outbox.rows().len(), 1);
    assert_eq!(sent_count(&f.reporter).await, 0);
}

#[tokio::test]
async fn a_play_that_ended_naturally_reports_the_full_length_once() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;
    f.clock.advance(200);

    f.reporter.try_finish().await;
    f.reporter.on_track_stopped().await;
    f.reporter.drain_outbox().await;

    assert_eq!(sent_count(&f.reporter).await, 1);
    assert!(f.outbox.rows().is_empty());
}

#[tokio::test]
async fn the_next_track_closes_an_offline_play_and_starts_its_own_row() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;
    f.clock.advance(60);

    f.reporter
        .on_offline_track_started(Some(8), 200, None)
        .await;

    let rows = f.outbox.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].progress.played_secs, 60.);
    assert_eq!(rows[1].play.track_id, 8);
}

#[tokio::test]
async fn nothing_is_sent_without_a_token_and_the_rows_stay() {
    let dir = tempfile::tempdir().unwrap();
    let clock = FakeClock::new();
    let outbox = Arc::new(FakeOutbox::default());
    let reporter = make_reporter(&dir, &clock, &outbox, false);
    reporter.on_offline_track_started(Some(7), 200, None).await;
    clock.advance(40);
    reporter.on_track_stopped().await;

    reporter.drain_outbox().await;

    assert_eq!(outbox.rows().len(), 1);
}

#[tokio::test]
async fn signing_out_drops_the_play_in_progress_and_keeps_the_finished_ones() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;
    f.clock.advance(40);
    f.reporter.try_finish().await;
    f.reporter.clear().await;
    assert_eq!(f.outbox.rows().len(), 1);

    f.reporter
        .on_offline_track_started(Some(8), 200, None)
        .await;
    f.reporter.clear().await;

    let tracks: Vec<u64> = f.outbox.rows().iter().map(|r| r.play.track_id).collect();
    assert_eq!(tracks, [7]);
}

#[tokio::test]
async fn a_pause_saves_the_time_listened_so_far() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;
    f.clock.advance(20);

    f.reporter.on_pause().await;

    assert_eq!(f.outbox.rows()[0].progress.played_secs, 20.);
}

#[tokio::test]
async fn a_seek_while_paused_does_not_start_the_clock() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;
    f.clock.advance(20);
    f.reporter.on_pause().await;

    f.reporter.on_seek().await;
    f.clock.advance(100);
    f.reporter.on_track_stopped().await;

    assert!(f.outbox.rows().is_empty());
}

#[tokio::test]
async fn a_finished_play_keeps_its_end_when_a_checkpoint_follows() {
    let f = fixture();
    f.reporter
        .on_offline_track_started(Some(7), 200, None)
        .await;
    f.clock.advance(200);
    f.reporter.try_finish().await;
    let finished = f.outbox.rows()[0].progress.clone();

    f.clock.advance(60);
    f.reporter.checkpoint().await;
    f.reporter.on_pause().await;

    assert_eq!(f.outbox.rows()[0].progress, finished);
    assert_eq!(finished.end_position_secs, 200.);
}

struct FakeUserTokens(u64);

#[async_trait]
impl TokenSource for FakeUserTokens {
    async fn token_snapshot(&self) -> Option<(String, String)> {
        let claims = base64::Engine::encode(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD,
            format!(r#"{{"uid":{}}}"#, self.0),
        );
        Some((format!("a.{claims}.c"), "client".to_string()))
    }

    async fn refresh_snapshot(&self) -> Option<(String, String)> {
        None
    }
}

fn write_queue(dir: &TempDir, crypto: &Crypto, user_ids: &[u64]) {
    let entries: Vec<_> = user_ids
        .iter()
        .map(|id| {
            serde_json::json!({
                "body": serde_json::json!({ "user": { "id": id } }).to_string(),
                "attempts": 0,
                "queued_at": sone_core::now_secs() as i64,
            })
        })
        .collect();
    let encrypted = crypto
        .encrypt(&serde_json::to_vec(&entries).unwrap())
        .unwrap();
    std::fs::write(dir.path().join("tidal_report_queue.bin"), encrypted).unwrap();
}

fn make_user_reporter(
    dir: &TempDir,
    crypto: Arc<Crypto>,
    tokens: Arc<dyn TokenSource>,
) -> TidalReporter {
    TidalReporter::new(
        tokens,
        Handle::current(),
        crypto,
        dir.path(),
        ProxiedHttp::blocked("tests send no requests"),
        true,
    )
}

async fn drain_queue_repeatedly(reporter: &TidalReporter) {
    for _ in 0..12 {
        reporter.drain_queue().await;
    }
}

#[tokio::test]
async fn the_queue_of_another_user_is_never_sent() {
    let dir = tempfile::tempdir().unwrap();
    let crypto = Arc::new(Crypto::for_tests());
    write_queue(&dir, &crypto, &[1, 2]);
    let reporter = make_user_reporter(&dir, crypto, Arc::new(FakeUserTokens(2)));

    drain_queue_repeatedly(&reporter).await;

    assert_eq!(reporter.queue_size().await, 1);
}

#[tokio::test]
async fn the_queue_waits_while_there_is_no_session() {
    let dir = tempfile::tempdir().unwrap();
    let crypto = Arc::new(Crypto::for_tests());
    write_queue(&dir, &crypto, &[1, 1]);
    let reporter = make_user_reporter(&dir, crypto, Arc::new(FakeTokens(false)));

    drain_queue_repeatedly(&reporter).await;

    assert_eq!(reporter.queue_size().await, 2);
}

#[tokio::test]
async fn the_queue_is_not_sent_under_a_token_without_a_user() {
    let dir = tempfile::tempdir().unwrap();
    let crypto = Arc::new(Crypto::for_tests());
    write_queue(&dir, &crypto, &[1]);
    let reporter = make_user_reporter(&dir, crypto, Arc::new(FakeTokens(true)));

    drain_queue_repeatedly(&reporter).await;

    assert_eq!(reporter.queue_size().await, 1);
}
