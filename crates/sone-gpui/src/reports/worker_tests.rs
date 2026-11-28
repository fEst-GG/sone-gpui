use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sone_core::crypto::Crypto;
use sone_net::proxy_http::ProxiedHttp;
use sone_services::discord::DiscordCommand;
use sone_services::scrobble::{
    AuthErrorNotifier, ScrobbleManager, ScrobbleProvider, ScrobbleResult, ScrobbleTrack,
};
use sone_services::tidal_report::TidalReporter;
use sone_store::LibraryStore;
use tidal_client::settings::{self, ListenBrainzCredentials, ScrobbleSettings, Settings};
use tokio::sync::mpsc::UnboundedSender;

use sone_services::tidal_report::StreamMeta;

use super::command::{DiscordTrack, StartReport, TidalPlay};
use super::outbox::StoreOutbox;
use super::services::{configure_discord, register_providers, DiscordSink, ReportServices};
use super::test_support::{FakeClock, FakeUserTokens};
use super::worker::{run, WorkerContext};
use super::ReportCommand;

#[derive(Default)]
pub(super) struct RecordingDiscord(Mutex<Vec<String>>);

impl DiscordSink for RecordingDiscord {
    fn send(&self, command: DiscordCommand) {
        let label = match command {
            DiscordCommand::SetMetadata { title, .. } => format!("metadata {title}"),
            DiscordCommand::SetPlaying {
                is_playing,
                position_secs,
            } => format!("playing {is_playing} {position_secs}"),
            DiscordCommand::Stop => "stop".into(),
            DiscordCommand::Seeked { position_secs } => format!("seeked {position_secs}"),
            DiscordCommand::SetStatusText { text } => format!("status {text}"),
            DiscordCommand::Connect => "connect".into(),
            DiscordCommand::Disconnect => "disconnect".into(),
        };
        self.0.lock().unwrap().push(label);
    }
}

impl RecordingDiscord {
    pub(super) fn labels(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

struct SilentNotifier;

impl AuthErrorNotifier for SilentNotifier {
    fn notify_auth_error(&self, _: &str) {}
}

#[derive(Default)]
struct RecordingProvider(Arc<Mutex<Vec<String>>>);

#[sone_services::async_trait]
impl ScrobbleProvider for RecordingProvider {
    fn name(&self) -> &str {
        "recorder"
    }

    fn is_authenticated(&self) -> bool {
        true
    }

    fn max_batch_size(&self) -> usize {
        50
    }

    async fn username(&self) -> Option<String> {
        None
    }

    async fn now_playing(&self, track: &ScrobbleTrack) -> ScrobbleResult {
        self.0.lock().unwrap().push(track.track.clone());
        ScrobbleResult::Ok
    }

    async fn scrobble(&self, _: &[ScrobbleTrack]) -> ScrobbleResult {
        ScrobbleResult::Ok
    }
}

pub(super) struct Fixture {
    pub(super) commands: UnboundedSender<ReportCommand>,
    clock: Arc<FakeClock>,
    pub(super) store: Arc<LibraryStore>,
    tidal: Arc<TidalReporter>,
    pub(super) discord: Arc<RecordingDiscord>,
    now_playing: Arc<Mutex<Vec<String>>>,
    pub(super) manager: Arc<ScrobbleManager>,
    settings_path: std::path::PathBuf,
    crypto: Arc<Crypto>,
    _dir: tempfile::TempDir,
}

pub(super) async fn start(settings: Settings) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let crypto = Arc::new(Crypto::for_tests());
    let http = ProxiedHttp::blocked("tests send no requests");
    let manager = Arc::new(ScrobbleManager::new(
        Arc::new(SilentNotifier),
        crypto.clone(),
        dir.path(),
        http.clone(),
    ));
    let clock = FakeClock::new();
    let store = Arc::new(LibraryStore::open_in_memory().unwrap());
    let account = sone_store::Account {
        user_id: 1,
        country_code: "DE".into(),
    };
    store.set_account(&account).unwrap();
    let tidal = Arc::new(
        TidalReporter::new(
            Arc::new(FakeUserTokens(1)),
            tokio::runtime::Handle::current(),
            crypto.clone(),
            dir.path(),
            http.clone(),
            true,
        )
        .with_clock(clock.clone())
        .with_outbox(Arc::new(StoreOutbox::new(store.clone()))),
    );
    let provider = RecordingProvider::default();
    let now_playing = provider.0.clone();
    manager.add_provider(Box::new(provider)).await;
    let discord = Arc::new(RecordingDiscord::default());
    let settings_path = dir.path().join("settings.json");
    let context = WorkerContext {
        services: ReportServices {
            scrobble: manager.clone(),
            tidal: tidal.clone(),
            discord: discord.clone(),
        },
        settings,
        settings_file: crate::settings::SettingsFile::new(settings_path.clone(), crypto.clone()).0,
        http,
    };
    let (commands, receiver) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(run(context, receiver));
    Fixture {
        commands,
        clock,
        store,
        tidal,
        discord,
        now_playing,
        manager,
        settings_path,
        crypto,
        _dir: dir,
    }
}

impl Fixture {
    pub(super) async fn settle(&self) {
        let (done, finished) = tokio::sync::oneshot::channel();
        self.commands.send(ReportCommand::Barrier(done)).unwrap();
        finished.await.unwrap();
    }

    async fn finish(&self) {
        let (done, finished) = tokio::sync::oneshot::channel();
        self.commands.send(ReportCommand::Quit(done)).unwrap();
        finished.await.unwrap();
    }
}

async fn wait_for(mut is_met: impl FnMut() -> bool) {
    let started_at = Instant::now();
    while !is_met() {
        assert!(started_at.elapsed() < Duration::from_secs(5), "never met");
        tokio::task::yield_now().await;
    }
}

pub(super) fn make_play(is_offline: bool) -> Box<StartReport> {
    let scrobble = ScrobbleTrack {
        artist: "Main".into(),
        track: "Song".into(),
        album: None,
        album_artist: None,
        duration_secs: 180,
        track_number: None,
        timestamp: 1,
        chosen_by_user: true,
        isrc: None,
        track_id: Some(1),
        recording_mbid: None,
        artist_primary: "Main".into(),
        artist_mbids: Vec::new(),
    };
    let discord = DiscordTrack {
        title: "Song".into(),
        artist: "Main".into(),
        album: String::new(),
        art_url: String::new(),
        duration_secs: 180.,
        url: "tidal://track/1".into(),
        quality_text: String::new(),
    };
    let tidal = TidalPlay {
        track_id: 1,
        duration_secs: 180,
        source: None,
        meta: StreamMeta::default(),
        is_offline,
    };
    Box::new(StartReport {
        scrobble,
        discord,
        tidal,
    })
}

#[test]
fn discord_connects_only_when_the_setting_is_on() {
    let mut settings = Settings {
        discord_status_text: "Listening".into(),
        discord_rpc: false,
        ..Settings::default()
    };
    let discord = RecordingDiscord::default();
    configure_discord(&discord, &settings);
    assert_eq!(discord.labels(), ["status Listening"]);

    settings.discord_rpc = true;
    let discord = RecordingDiscord::default();
    configure_discord(&discord, &settings);
    assert_eq!(discord.labels(), ["status Listening", "connect"]);
}

#[tokio::test]
async fn a_started_play_sets_the_presence_and_announces_the_track() {
    let fixture = start(Settings::default()).await;

    fixture
        .commands
        .send(ReportCommand::Started(make_play(false)))
        .unwrap();
    fixture.finish().await;
    wait_for(|| !fixture.now_playing.lock().unwrap().is_empty()).await;

    assert_eq!(*fixture.now_playing.lock().unwrap(), ["Song"]);
    assert_eq!(
        fixture.discord.labels(),
        ["metadata Song", "playing true 0", "disconnect"]
    );
}

#[tokio::test]
async fn pause_resume_seek_and_stop_reach_discord() {
    let fixture = start(Settings::default()).await;

    for command in [
        ReportCommand::Paused { position_secs: 5. },
        ReportCommand::Resumed { position_secs: 5. },
        ReportCommand::Seeked { position_secs: 40. },
        ReportCommand::Stopped,
    ] {
        fixture.commands.send(command).unwrap();
    }
    fixture.finish().await;

    assert_eq!(
        fixture.discord.labels(),
        [
            "playing false 5",
            "playing true 5",
            "seeked 40",
            "stop",
            "disconnect"
        ]
    );
}

#[tokio::test]
async fn signing_out_disconnects_discord_and_forgets_the_scrobbling_accounts() {
    let accounts = ScrobbleSettings {
        listenbrainz: Some(ListenBrainzCredentials {
            token: "token".into(),
            username: "someone".into(),
        }),
        ..ScrobbleSettings::default()
    };
    let stored = Settings {
        scrobble: accounts,
        ..Settings::default()
    };
    let fixture = start(stored.clone()).await;
    settings::save(&fixture.settings_path, &fixture.crypto, &stored).unwrap();
    while !is_connected(&fixture.manager).await {
        tokio::task::yield_now().await;
    }

    fixture.commands.send(ReportCommand::SignedOut).unwrap();
    fixture.finish().await;

    let reloaded = settings::load(&fixture.settings_path, &fixture.crypto).unwrap();
    assert!(reloaded.scrobble.listenbrainz.is_none());
    assert_eq!(
        fixture.discord.labels(),
        ["stop", "disconnect", "disconnect"]
    );
    assert!(!is_connected(&fixture.manager).await);
}

#[tokio::test]
async fn a_rejected_session_keeps_the_scrobbling_accounts_and_turns_discord_off() {
    let accounts = ScrobbleSettings {
        listenbrainz: Some(ListenBrainzCredentials {
            token: "token".into(),
            username: "someone".into(),
        }),
        ..ScrobbleSettings::default()
    };
    let stored = Settings {
        scrobble: accounts,
        ..Settings::default()
    };
    let fixture = start(stored.clone()).await;
    settings::save(&fixture.settings_path, &fixture.crypto, &stored).unwrap();
    while !is_connected(&fixture.manager).await {
        tokio::task::yield_now().await;
    }

    fixture.commands.send(ReportCommand::SessionEnded).unwrap();
    fixture.finish().await;

    let reloaded = settings::load(&fixture.settings_path, &fixture.crypto).unwrap();
    assert!(reloaded.scrobble.listenbrainz.is_some());
    assert_eq!(
        fixture.discord.labels(),
        ["stop", "disconnect", "disconnect"]
    );
    assert!(is_connected(&fixture.manager).await);
}

async fn is_connected(manager: &ScrobbleManager) -> bool {
    let statuses = manager.provider_statuses().await;
    statuses.iter().any(|status| status.connected)
}

#[tokio::test]
async fn signing_in_reconnects_discord_by_the_saved_setting() {
    let fixture = start(Settings::default()).await;
    let stored = Settings {
        discord_rpc: true,
        discord_status_text: "Listening".into(),
        ..Settings::default()
    };
    settings::save(&fixture.settings_path, &fixture.crypto, &stored).unwrap();

    fixture.commands.send(ReportCommand::SignedIn).unwrap();
    fixture.finish().await;
    assert_eq!(
        fixture.discord.labels(),
        ["status Listening", "connect", "disconnect"]
    );

    let disabled = Settings {
        discord_rpc: false,
        ..stored
    };
    settings::save(&fixture.settings_path, &fixture.crypto, &disabled).unwrap();
    fixture.commands.send(ReportCommand::SignedIn).unwrap();
    fixture.finish().await;
    assert_eq!(
        fixture.discord.labels()[3..],
        ["status Listening", "disconnect"]
    );
}

#[tokio::test]
async fn saved_accounts_become_scrobbling_providers() {
    let dir = tempfile::tempdir().unwrap();
    let http = ProxiedHttp::blocked("tests send no requests");
    let manager = ScrobbleManager::new(
        Arc::new(SilentNotifier),
        Arc::new(Crypto::for_tests()),
        dir.path(),
        http.clone(),
    );
    let mut settings = Settings::default();
    settings.scrobble.listenbrainz = Some(ListenBrainzCredentials {
        token: "token".into(),
        username: "someone".into(),
    });

    register_providers(&manager, &settings, &http).await;

    let statuses = manager.provider_statuses().await;
    let status = statuses.iter().find(|s| s.name == "listenbrainz").unwrap();
    assert!(status.connected);
    assert_eq!(status.username.as_deref(), Some("someone"));
}

pub(super) async fn wait_until_stored(fixture: &Fixture, count: u64) {
    wait_for(|| fixture.store.offline_play_count().unwrap() == count).await;
}

async fn wait_until_queued(fixture: &Fixture, count: usize) {
    let started_at = Instant::now();
    while fixture.tidal.queue_size().await != count {
        assert!(started_at.elapsed() < Duration::from_secs(5), "never met");
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn an_offline_start_opens_a_row_and_an_online_one_does_not() {
    let fixture = start(Settings::default()).await;

    fixture
        .commands
        .send(ReportCommand::Started(make_play(false)))
        .unwrap();
    fixture.finish().await;
    assert_eq!(fixture.store.offline_play_count().unwrap(), 0);

    fixture
        .commands
        .send(ReportCommand::Started(make_play(true)))
        .unwrap();
    wait_until_stored(&fixture, 1).await;
}

#[tokio::test]
async fn pause_and_stop_close_the_play_by_the_time_listened() {
    let fixture = start(Settings::default()).await;
    let started = ReportCommand::Started(make_play(true));
    fixture.commands.send(started).unwrap();
    fixture.settle().await;

    fixture.clock.advance(20);
    fixture
        .commands
        .send(ReportCommand::Paused { position_secs: 20. })
        .unwrap();
    fixture.settle().await;
    fixture.clock.advance(500);
    fixture
        .commands
        .send(ReportCommand::Resumed { position_secs: 20. })
        .unwrap();
    fixture.settle().await;
    fixture.clock.advance(15);
    fixture.commands.send(ReportCommand::Stopped).unwrap();
    fixture.finish().await;

    assert_eq!(fixture.store.offline_play_count().unwrap(), 1);
    let played = fixture.store.offline_plays().unwrap()[0]
        .progress
        .played_secs;
    assert_eq!(played, 35.);
}

#[tokio::test]
async fn a_drain_sends_the_recorded_plays_once() {
    let fixture = start(Settings::default()).await;
    let started = ReportCommand::Started(make_play(true));
    fixture.commands.send(started).unwrap();
    fixture.settle().await;
    fixture.clock.advance(40);
    fixture.commands.send(ReportCommand::Stopped).unwrap();
    fixture.commands.send(ReportCommand::Drain).unwrap();
    fixture.commands.send(ReportCommand::Drain).unwrap();
    fixture.finish().await;

    wait_until_stored(&fixture, 0).await;
    wait_until_queued(&fixture, 1).await;
}

#[tokio::test]
async fn signing_out_drops_the_play_in_progress() {
    let fixture = start(Settings::default()).await;
    let started = ReportCommand::Started(make_play(true));
    fixture.commands.send(started).unwrap();
    wait_until_stored(&fixture, 1).await;

    fixture.commands.send(ReportCommand::SignedOut).unwrap();
    fixture.settle().await;

    assert_eq!(fixture.store.offline_play_count().unwrap(), 0);
}

#[tokio::test]
async fn a_track_that_ends_closes_the_play_at_its_full_length() {
    let fixture = start(Settings::default()).await;
    let started = ReportCommand::Started(make_play(true));
    fixture.commands.send(started).unwrap();
    fixture.settle().await;
    fixture.clock.advance(100);

    fixture.commands.send(ReportCommand::Finished).unwrap();
    fixture.settle().await;

    let stored = fixture.store.offline_plays().unwrap();
    assert_eq!(stored[0].progress.end_position_secs, 180.);
}
