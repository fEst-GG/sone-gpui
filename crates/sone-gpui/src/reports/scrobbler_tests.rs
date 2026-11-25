use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sone_services::scrobble::{ScrobbleProvider, ScrobbleResult, ScrobbleTrack};
use tidal_client::settings::Settings;

use super::worker_tests::{make_play, start, Fixture};
use super::{NewScrobbler, ReportCommand, ScrobblerOverview};

struct FakeScrobbler {
    name: &'static str,
    announced: Arc<Mutex<Vec<String>>>,
}

#[sone_services::async_trait]
impl ScrobbleProvider for FakeScrobbler {
    fn name(&self) -> &str {
        self.name
    }

    fn is_authenticated(&self) -> bool {
        true
    }

    fn max_batch_size(&self) -> usize {
        50
    }

    async fn username(&self) -> Option<String> {
        Some("listener".into())
    }

    async fn now_playing(&self, track: &ScrobbleTrack) -> ScrobbleResult {
        self.announced.lock().unwrap().push(track.track.clone());
        ScrobbleResult::Ok
    }

    async fn scrobble(&self, _: &[ScrobbleTrack]) -> ScrobbleResult {
        ScrobbleResult::Ok
    }
}

async fn list_scrobblers(fixture: &Fixture) -> ScrobblerOverview {
    let (reply, overview) = tokio::sync::oneshot::channel();
    fixture
        .commands
        .send(ReportCommand::ListScrobblers(reply))
        .unwrap();
    overview.await.unwrap()
}

#[tokio::test]
async fn a_scrobbler_added_while_running_receives_the_plays_until_it_is_removed() {
    let fixture = start(Settings::default()).await;
    let announced = Arc::new(Mutex::new(Vec::new()));
    let provider = FakeScrobbler {
        name: "listenbrainz",
        announced: announced.clone(),
    };

    fixture
        .commands
        .send(ReportCommand::AddScrobbler(NewScrobbler(Box::new(
            provider,
        ))))
        .unwrap();
    fixture
        .commands
        .send(ReportCommand::Started(make_play(false)))
        .unwrap();
    let started_at = Instant::now();
    while announced.lock().unwrap().is_empty() {
        assert!(
            started_at.elapsed() < Duration::from_secs(5),
            "never announced"
        );
        tokio::task::yield_now().await;
    }

    let listed = list_scrobblers(&fixture).await;
    let status = listed
        .statuses
        .iter()
        .find(|status| status.name == "listenbrainz")
        .unwrap();
    assert!(status.is_connected);
    assert_eq!(status.username.as_deref(), Some("listener"));
    assert_eq!(listed.queue_size, 0);

    fixture
        .commands
        .send(ReportCommand::RemoveScrobbler("listenbrainz".into()))
        .unwrap();
    let listed = list_scrobblers(&fixture).await;
    assert!(listed.statuses.iter().all(|status| !status.is_connected));
}
