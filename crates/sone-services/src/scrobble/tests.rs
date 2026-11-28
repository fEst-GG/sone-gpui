use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sone_core::crypto::Crypto;
use sone_net::proxy::{HostCaps, ProxyPlan};
use sone_net::proxy_http::ProxiedHttp;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::lastfm::AudioscrobblerProvider;
use super::listenbrainz::ListenBrainzProvider;
use super::{AuthErrorNotifier, ScrobbleManager, ScrobbleProvider, ScrobbleResult, ScrobbleTrack};

struct FakeServer {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl FakeServer {
    async fn start(reply: impl Fn(&str) -> (u16, String) + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let reply = Arc::new(reply);
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let (seen, reply) = (seen.clone(), reply.clone());
                tokio::spawn(async move {
                    let request = read_request(&mut socket).await.to_lowercase();
                    seen.lock().unwrap().push(request.clone());
                    let (status, body) = reply(&request);
                    let response = format!(
                        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                });
            }
        });
        Self { url, requests }
    }

    fn request_count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }

    fn last_request(&self) -> String {
        self.requests.lock().unwrap().last().cloned().unwrap()
    }
}

async fn read_request(socket: &mut tokio::net::TcpStream) -> String {
    let mut received = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let count = socket.read(&mut buffer).await.unwrap_or(0);
        received.extend_from_slice(&buffer[..count]);
        let text = String::from_utf8_lossy(&received).to_string();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            if count == 0 {
                return text;
            }
            continue;
        };
        let length = head
            .to_lowercase()
            .lines()
            .find_map(|line| line.strip_prefix("content-length:")?.trim().parse().ok())
            .unwrap_or(0usize);
        if body.len() >= length || count == 0 {
            return text;
        }
    }
}

#[derive(Default)]
struct RecordingNotifier(Mutex<Vec<String>>);

impl AuthErrorNotifier for RecordingNotifier {
    fn notify_auth_error(&self, provider: &str) {
        self.0.lock().unwrap().push(provider.to_string());
    }
}

impl RecordingNotifier {
    fn names(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

fn make_http() -> ProxiedHttp {
    ProxiedHttp::from_plan(&ProxyPlan::Direct, &HostCaps::assume_all_present())
}

fn make_track() -> ScrobbleTrack {
    ScrobbleTrack {
        artist: "Artist".into(),
        track: "Song".into(),
        album: None,
        album_artist: None,
        duration_secs: 200,
        track_number: None,
        timestamp: 1,
        chosen_by_user: true,
        isrc: None,
        track_id: None,
        recording_mbid: None,
        artist_primary: String::new(),
        artist_mbids: Vec::new(),
    }
}

struct Fixture {
    manager: ScrobbleManager,
    notifier: Arc<RecordingNotifier>,
    _dir: tempfile::TempDir,
}

fn make_fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let notifier = Arc::new(RecordingNotifier::default());
    let manager = ScrobbleManager::new(
        notifier.clone(),
        Arc::new(Crypto::for_tests()),
        dir.path(),
        make_http(),
    )
    .with_auth_recheck_delay(Duration::from_millis(1));
    Fixture {
        manager,
        notifier,
        _dir: dir,
    }
}

async fn make_audioscrobbler(
    name: &'static str,
    server: &FakeServer,
    session_key: &str,
) -> Box<dyn ScrobbleProvider> {
    let api_url: &'static str = Box::leak(format!("{}/2.0/", server.url).into_boxed_str());
    let provider = AudioscrobblerProvider::new(
        name,
        api_url,
        "https://example.test/auth/",
        "key".into(),
        "secret".into(),
        make_http(),
    );
    provider
        .set_session(session_key.into(), "listener".into())
        .await;
    Box::new(provider)
}

async fn make_listenbrainz(server: &FakeServer, token: &str) -> Box<dyn ScrobbleProvider> {
    let provider = ListenBrainzProvider::new(make_http()).with_api_base(server.url.clone());
    provider.set_token(token.into(), "listener".into()).await;
    Box::new(provider)
}

fn reject_stale_audioscrobbler(request: &str) -> (u16, String) {
    match request.contains("sk=stale") {
        true => (403, r#"{"error":9,"message":"Invalid session key"}"#.into()),
        false => (200, "{}".into()),
    }
}

fn reject_stale_listenbrainz(request: &str) -> (u16, String) {
    match request.contains("token stale") {
        true => (
            401,
            r#"{"code":401,"error":"Invalid authorization token."}"#.into(),
        ),
        false => (200, r#"{"status":"ok"}"#.into()),
    }
}

async fn assert_rejection_then_reconnect(
    name: &'static str,
    fixture: &Fixture,
    server: &FakeServer,
    stale: Box<dyn ScrobbleProvider>,
    fresh: Box<dyn ScrobbleProvider>,
    fresh_marker: &str,
    rejection_requests: usize,
) {
    let manager = &fixture.manager;
    manager.add_provider(stale).await;

    manager.on_track_started(make_track()).await;
    manager.dispatch_scrobble(make_track()).await;
    manager.dispatch_scrobble(make_track()).await;

    assert_eq!(fixture.notifier.names(), [name]);
    assert_eq!(server.request_count(), rejection_requests);
    assert_eq!(manager.queue_size().await, 2);
    let statuses = manager.provider_statuses().await;
    let status = statuses.iter().find(|status| status.name == name).unwrap();
    assert!(!status.connected);

    manager.add_provider(fresh).await;
    manager.drain_queue().await;

    assert_eq!(manager.queue_size().await, 0);
    assert_eq!(server.request_count(), rejection_requests + 1);
    assert!(server.last_request().contains(fresh_marker));
    assert_eq!(fixture.notifier.names(), [name]);
    let statuses = manager.provider_statuses().await;
    let status = statuses.iter().find(|status| status.name == name).unwrap();
    assert!(status.connected);
}

#[tokio::test]
async fn a_rejected_audioscrobbler_session_prompts_once_and_a_reconnect_resends_the_plays() {
    for name in ["lastfm", "librefm"] {
        let fixture = make_fixture();
        let server = FakeServer::start(reject_stale_audioscrobbler).await;
        let stale = make_audioscrobbler(name, &server, "stale").await;
        let fresh = make_audioscrobbler(name, &server, "fresh").await;

        let rejection_requests = if name == "librefm" { 2 } else { 1 };
        assert_rejection_then_reconnect(
            name,
            &fixture,
            &server,
            stale,
            fresh,
            "sk=fresh",
            rejection_requests,
        )
        .await;
    }
}

#[tokio::test]
async fn a_rejected_listenbrainz_token_prompts_once_and_a_reconnect_resends_the_plays() {
    let fixture = make_fixture();
    let server = FakeServer::start(reject_stale_listenbrainz).await;
    let stale = make_listenbrainz(&server, "stale").await;
    let fresh = make_listenbrainz(&server, "fresh").await;

    assert_rejection_then_reconnect(
        "listenbrainz",
        &fixture,
        &server,
        stale,
        fresh,
        "token fresh",
        1,
    )
    .await;
}

#[tokio::test]
async fn a_failed_authentication_code_from_the_audioscrobbler_api_is_a_rejection() {
    let fixture = make_fixture();
    let server = FakeServer::start(|_| {
        (
            403,
            r#"{"error":4,"message":"Authentication Failed"}"#.into(),
        )
    })
    .await;
    let provider = make_audioscrobbler("lastfm", &server, "stale").await;
    fixture.manager.add_provider(provider).await;

    fixture.manager.dispatch_scrobble(make_track()).await;

    assert_eq!(fixture.notifier.names(), ["lastfm"]);
}

#[tokio::test]
async fn a_temporary_server_error_queues_the_play_without_asking_to_reconnect() {
    let fixture = make_fixture();
    let audioscrobbler = FakeServer::start(|_| {
        (
            503,
            r#"{"error":16,"message":"Temporarily unavailable"}"#.into(),
        )
    })
    .await;
    let listenbrainz = FakeServer::start(|_| (500, "{}".into())).await;
    let manager = &fixture.manager;
    manager
        .add_provider(make_audioscrobbler("lastfm", &audioscrobbler, "session").await)
        .await;
    manager
        .add_provider(make_listenbrainz(&listenbrainz, "token").await)
        .await;

    manager.dispatch_scrobble(make_track()).await;

    assert!(fixture.notifier.names().is_empty());
    assert_eq!(manager.queue_size().await, 2);
    let statuses = manager.provider_statuses().await;
    for name in ["lastfm", "listenbrainz"] {
        assert!(
            statuses
                .iter()
                .find(|status| status.name == name)
                .unwrap()
                .connected
        );
    }
}

#[tokio::test]
async fn removing_a_rejected_provider_forgets_the_rejection() {
    let fixture = make_fixture();
    let server = FakeServer::start(reject_stale_audioscrobbler).await;
    let manager = &fixture.manager;
    manager
        .add_provider(make_audioscrobbler("lastfm", &server, "stale").await)
        .await;
    manager.dispatch_scrobble(make_track()).await;

    manager.remove_provider("lastfm").await;
    manager
        .add_provider(make_audioscrobbler("lastfm", &server, "stale").await)
        .await;
    manager.dispatch_scrobble(make_track()).await;

    assert_eq!(fixture.notifier.names(), ["lastfm", "lastfm"]);
}

#[tokio::test]
async fn a_librefm_session_error_that_clears_on_the_second_try_is_not_a_rejection() {
    let fixture = make_fixture();
    let attempts = Arc::new(AtomicUsize::new(0));
    let counter = attempts.clone();
    let server = FakeServer::start(move |_| match counter.fetch_add(1, Ordering::SeqCst) {
        0 => (403, r#"{"error":9,"message":"Invalid session key"}"#.into()),
        _ => (200, "{}".into()),
    })
    .await;
    fixture
        .manager
        .add_provider(make_audioscrobbler("librefm", &server, "session").await)
        .await;

    fixture.manager.dispatch_scrobble(make_track()).await;

    assert!(fixture.notifier.names().is_empty());
    assert_eq!(server.request_count(), 2);
    assert_eq!(fixture.manager.queue_size().await, 0);
}

#[tokio::test]
async fn a_lastfm_session_error_is_not_asked_again_before_rejecting() {
    let fixture = make_fixture();
    let server = FakeServer::start(reject_stale_audioscrobbler).await;
    fixture
        .manager
        .add_provider(make_audioscrobbler("lastfm", &server, "stale").await)
        .await;

    fixture.manager.dispatch_scrobble(make_track()).await;

    assert_eq!(server.request_count(), 1);
}

#[tokio::test]
async fn a_late_rejection_from_a_replaced_provider_does_not_reject_its_replacement() {
    let fixture = make_fixture();
    let server = FakeServer::start(|_| (200, "{}".into())).await;
    let manager = &fixture.manager;
    manager
        .add_provider(make_audioscrobbler("lastfm", &server, "old").await)
        .await;
    let generation = manager.generation("lastfm");
    manager
        .add_provider(make_audioscrobbler("lastfm", &server, "new").await)
        .await;

    manager.reject("lastfm", generation, "late");

    assert!(fixture.notifier.names().is_empty());
    assert!(!manager.is_rejected("lastfm"));
}

struct FakeLibrefmProvider {
    calls: Arc<tokio::sync::Notify>,
}

#[async_trait::async_trait]
impl ScrobbleProvider for FakeLibrefmProvider {
    fn name(&self) -> &str {
        "librefm"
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
    async fn now_playing(&self, _: &ScrobbleTrack) -> ScrobbleResult {
        ScrobbleResult::AuthError("rejected".into())
    }
    async fn scrobble(&self, _: &[ScrobbleTrack]) -> ScrobbleResult {
        self.calls.notify_one();
        ScrobbleResult::AuthError("rejected".into())
    }
}

#[tokio::test]
async fn a_reconnect_is_not_held_up_by_a_librefm_recheck() {
    let mut fixture = make_fixture();
    fixture.manager = fixture
        .manager
        .with_auth_recheck_delay(Duration::from_secs(3600));
    let calls = Arc::new(tokio::sync::Notify::new());
    fixture
        .manager
        .add_provider(Box::new(FakeLibrefmProvider {
            calls: calls.clone(),
        }))
        .await;

    let dispatch = fixture.manager.dispatch_scrobble(make_track());
    let reconnect = async {
        calls.notified().await;
        let replacement = FakeLibrefmProvider {
            calls: Arc::new(tokio::sync::Notify::new()),
        };
        fixture.manager.add_provider(Box::new(replacement)).await;
    };
    let outcome = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::select! {
            _ = dispatch => panic!("the recheck delay elapsed"),
            _ = reconnect => {}
        }
    })
    .await;
    assert!(
        outcome.is_ok(),
        "the reconnect waited for the recheck delay"
    );
}
