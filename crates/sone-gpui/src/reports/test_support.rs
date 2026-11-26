use std::cell::RefCell;
use std::rc::Rc;

use super::{ReportCommand, ReportSink, ScrobblerOverview, StartReport};

#[derive(Clone, Default)]
pub(crate) struct RecordingSink {
    pub(crate) labels: Rc<RefCell<Vec<String>>>,
    pub(crate) starts: Rc<RefCell<Vec<StartReport>>>,
    pub(crate) overview: Rc<RefCell<ScrobblerOverview>>,
}

impl ReportSink for RecordingSink {
    fn send(&self, command: ReportCommand) {
        let label = match command {
            ReportCommand::Barrier(done) => {
                let _ = done.send(());
                return;
            }
            ReportCommand::Started(play) => {
                let id = play.scrobble.track_id.unwrap();
                let label = match play.scrobble.chosen_by_user {
                    true => format!("started {id} chosen"),
                    false => format!("started {id} automatic"),
                };
                self.starts.borrow_mut().push(*play);
                label
            }
            ReportCommand::Paused { position_secs } => format!("paused {position_secs}"),
            ReportCommand::Resumed { position_secs } => format!("resumed {position_secs}"),
            ReportCommand::Seeked { position_secs } => format!("seeked {position_secs}"),
            ReportCommand::Finished => "finished".into(),
            ReportCommand::Stopped => "stopped".into(),
            ReportCommand::Checkpoint => "checkpoint".into(),
            ReportCommand::Drain => "drain".into(),
            ReportCommand::SetPlayReporting(is_enabled) => format!("reporting {is_enabled}"),
            ReportCommand::SetDiscordEnabled(is_enabled) => format!("discord {is_enabled}"),
            ReportCommand::SetDiscordStatusText(text) => format!("discord text {text}"),
            ReportCommand::AddScrobbler(provider) => format!("add scrobbler {}", provider.0.name()),
            ReportCommand::RemoveScrobbler(name) => format!("remove scrobbler {name}"),
            ReportCommand::ListScrobblers(reply) => {
                let _ = reply.send(self.overview.borrow().clone());
                "list scrobblers".into()
            }
            ReportCommand::SignedIn => "signed in".into(),
            ReportCommand::SignedOut => "signed out".into(),
            ReportCommand::SessionEnded => "session ended".into(),
            ReportCommand::Quit(done) => {
                let _ = done.send(());
                "quit".into()
            }
        };
        self.labels.borrow_mut().push(label);
    }
}

impl RecordingSink {
    pub(crate) fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.labels.borrow_mut())
    }
}

pub(crate) fn disable_gapless(
    player: &gpui_kit::Entity<crate::playback::Player>,
    cx: &mut impl gpui_kit::AppContext,
) {
    let settings = crate::playback::GaplessSettings {
        is_gapless: false,
        is_exclusive: false,
        is_bit_perfect: false,
    };
    player.update(cx, |player, cx| player.apply_gapless_settings(settings, cx));
}

pub(crate) struct FakeClock {
    start: std::time::Instant,
    elapsed_millis: std::sync::atomic::AtomicU64,
}

impl FakeClock {
    pub(crate) fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            start: std::time::Instant::now(),
            elapsed_millis: std::sync::atomic::AtomicU64::new(0),
        })
    }

    pub(crate) fn advance(&self, secs: u64) {
        let millis = secs * 1000;
        self.elapsed_millis
            .fetch_add(millis, std::sync::atomic::Ordering::SeqCst);
    }
}

impl sone_services::tidal_report::Clock for FakeClock {
    fn now(&self) -> std::time::Instant {
        let millis = self
            .elapsed_millis
            .load(std::sync::atomic::Ordering::SeqCst);
        self.start + std::time::Duration::from_millis(millis)
    }

    fn now_ms(&self) -> i64 {
        let millis = self
            .elapsed_millis
            .load(std::sync::atomic::Ordering::SeqCst);
        1_700_000_000_000 + millis as i64
    }
}

pub(crate) struct FakeUserTokens(pub(crate) u64);

#[sone_services::async_trait]
impl sone_services::tidal_report::TokenSource for FakeUserTokens {
    async fn token_snapshot(&self) -> Option<(String, String)> {
        let claims = base64::Engine::encode(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD,
            format!(r#"{{"uid":{}}}"#, self.0),
        );
        Some((format!("a.{claims}.c"), "client".into()))
    }

    async fn refresh_snapshot(&self) -> Option<(String, String)> {
        None
    }
}

pub(crate) struct NullDiscord;

impl super::DiscordSink for NullDiscord {
    fn send(&self, _: sone_services::discord::DiscordCommand) {}
}

pub(crate) struct LiveReports {
    commands: tokio::sync::mpsc::UnboundedSender<ReportCommand>,
    pub(crate) clock: std::sync::Arc<FakeClock>,
    pub(crate) tidal: std::sync::Arc<sone_services::tidal_report::TidalReporter>,
    pub(crate) store: std::sync::Arc<sone_store::LibraryStore>,
    _reports: gpui_kit::Entity<super::PlayReports>,
    _dir: tempfile::TempDir,
}

impl LiveReports {
    pub(crate) fn settle(&self, cx: &mut gpui_kit::VisualTestContext) {
        let (done, finished) = tokio::sync::oneshot::channel();
        self.commands.send(ReportCommand::Barrier(done)).unwrap();
        cx.update(|_, cx| crate::backend::AppState::global(cx).block_on(finished))
            .unwrap();
    }

    pub(crate) fn queued_count(&self, cx: &mut gpui_kit::VisualTestContext) -> usize {
        cx.update(|_, cx| crate::backend::AppState::global(cx).block_on(self.tidal.queue_size()))
    }
}

pub(crate) fn attach_live_reports(
    player: &gpui_kit::Entity<crate::playback::Player>,
    cx: &mut gpui_kit::TestAppContext,
) -> LiveReports {
    use std::sync::Arc;

    use sone_core::crypto::Crypto;
    use sone_net::proxy_http::ProxiedHttp;
    use sone_services::scrobble::{AuthErrorNotifier, ScrobbleManager};
    use sone_services::tidal_report::TidalReporter;

    struct SilentNotifier;
    impl AuthErrorNotifier for SilentNotifier {
        fn notify_auth_error(&self, _: &str) {}
    }

    let dir = tempfile::tempdir().unwrap();
    let crypto = Arc::new(Crypto::for_tests());
    let blocked = ProxiedHttp::blocked("tests send no requests");
    let clock = FakeClock::new();
    let (store, handle) = cx.update(|cx| {
        let state = crate::backend::AppState::global(cx);
        (state.collection.store().clone(), state.runtime_handle())
    });
    let tokens = Arc::new(FakeUserTokens(1));
    let tidal = Arc::new(
        TidalReporter::new(
            tokens,
            handle,
            crypto.clone(),
            dir.path(),
            blocked.clone(),
            true,
        )
        .with_clock(clock.clone())
        .with_outbox(Arc::new(super::outbox::StoreOutbox::new(store.clone()))),
    );
    let scrobble = Arc::new(ScrobbleManager::new(
        Arc::new(SilentNotifier),
        crypto.clone(),
        dir.path(),
        blocked.clone(),
    ));
    let services = super::services::ReportServices {
        scrobble,
        tidal: tidal.clone(),
        discord: Arc::new(NullDiscord),
    };
    let (sink, receiver) = super::worker::ServiceReports::channel();
    let commands = sink.commands();
    let context = super::worker::WorkerContext {
        services,
        settings: tidal_client::settings::Settings::default(),
        settings_file: crate::settings::SettingsFile::new(dir.path().join("settings.json"), crypto)
            .0,
        http: blocked,
    };
    cx.update(|cx| {
        drop(
            crate::backend::AppState::global(cx)
                .spawn_detached(super::worker::run(context, receiver)),
        );
    });
    let (_notices, receiver) = tokio::sync::mpsc::unbounded_channel();
    let reports =
        cx.update(|cx| super::PlayReports::with_sink(Box::new(sink), receiver, player.clone(), cx));
    LiveReports {
        commands,
        clock,
        tidal,
        store,
        _reports: reports,
        _dir: dir,
    }
}
