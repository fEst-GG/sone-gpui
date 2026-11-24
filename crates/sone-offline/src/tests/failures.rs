use std::sync::atomic::Ordering;

use fake_tidal::{FakeMedia, Fault};
use sone_net::proxy::HostCaps;
use sone_net::ProxySettings;
use sone_store::{OfflineCollection, OfflineState};

use super::fixture::Fixture;
use crate::PauseReason;

fn read_error(fixture: &Fixture, track_id: u64) -> String {
    let track = fixture.collection.store().offline_track(track_id).unwrap();
    track.and_then(|track| track.error).unwrap_or_default()
}

#[tokio::test]
async fn a_protected_track_is_unavailable_and_its_media_is_never_requested() {
    let mut fixture = Fixture::start().await;
    let media = |track_id, edit: fn(&mut FakeMedia)| {
        let mut media = FakeMedia::generate(track_id);
        edit(&mut media);
        fixture.server.state().media.insert(track_id, media);
    };
    media(1, |media| media.is_protected = true);
    media(2, |media| media.has_content_protection = true);
    media(3, |media| media.is_preview = true);
    fixture.love(&[1, 2, 3, 4]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;

    for id in [1, 2, 3] {
        fixture.wait_for(id, OfflineState::Unavailable).await;
        assert!(fixture.media_requests(id).is_empty());
    }
    fixture.wait_for(4, OfflineState::Ready).await;

    assert!(read_error(&fixture, 1).contains("copy protection"));
    assert!(read_error(&fixture, 3).contains("preview"));
    assert!(fixture.offline.find(1).is_err());
    assert_eq!(fixture.list_files().len(), 1);
    let requests = fixture.server.requests_to("GET", "trackManifests");
    assert!(requests
        .iter()
        .all(|request| request.query("usage") == "DOWNLOAD"));
    assert!(fixture.server.requests_to("GET", "playbackinfo").is_empty());
}

#[tokio::test]
async fn media_found_encrypted_in_its_first_segment_is_not_kept() {
    let mut fixture = Fixture::start().await;
    let media = FakeMedia::generate(1).with_sample_entry(b"enca");
    fixture.server.state().media.insert(1, media);
    fixture.love(&[1]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;

    fixture.wait_for(1, OfflineState::Unavailable).await;
    fixture
        .wait_until(|fixture| fixture.list_files().is_empty())
        .await;

    assert_eq!(fixture.media_requests(1).len(), 1);
}

#[tokio::test]
async fn a_failing_track_does_not_hold_up_the_queue() {
    let mut fixture = Fixture::start().await;
    fixture
        .server
        .fail_next("GET", "/media/2/", Fault::Status(500, "{}".into()));
    fixture
        .server
        .fail_next("GET", "trackManifests/3", Fault::Status(404, "{}".into()));
    fixture
        .server
        .fail_next("GET", "/media/4/", Fault::DropBeforeApply);
    fixture.love(&[1, 2, 3, 4, 5, 6]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;

    for id in [1, 5, 6] {
        fixture.wait_for(id, OfflineState::Ready).await;
    }
    fixture.wait_for(2, OfflineState::Failed).await;
    fixture.wait_for(3, OfflineState::Unavailable).await;
    fixture.wait_for(4, OfflineState::Failed).await;
}

#[tokio::test]
async fn a_failed_track_is_tried_again() {
    let mut fixture = Fixture::start_with(|options| options.track_retry_secs = 0).await;
    fixture
        .server
        .fail_next("GET", "/media/1/", Fault::Status(503, "{}".into()));
    fixture.love(&[1]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;

    fixture.wait_for(1, OfflineState::Ready).await;

    let store = fixture.collection.store();
    let track = store.offline_track(1).unwrap().unwrap();
    assert_eq!((track.attempts, track.error), (0, None));
}

#[tokio::test]
async fn downloads_pause_without_a_network_and_continue_with_it() {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1]).await;
    fixture.http.block("no route");
    fixture
        .collection
        .enable_offline(&OfflineCollection::LovedTracks)
        .unwrap();
    fixture
        .wait_until(|fixture| fixture.offline.pause_reason() == Some(PauseReason::NoNetwork))
        .await;
    let store = fixture.collection.store();
    assert_eq!(store.offline_track(1).unwrap().unwrap().attempts, 0);

    fixture
        .http
        .apply(&ProxySettings::default(), &HostCaps::assume_all_present())
        .unwrap();
    fixture.wait_for(1, OfflineState::Ready).await;

    fixture
        .wait_until(|fixture| fixture.offline.pause_reason().is_none())
        .await;
}

#[tokio::test]
async fn downloads_pause_while_the_disk_is_full() {
    let mut fixture = Fixture::start().await;
    fixture.free_bytes.store(0, Ordering::SeqCst);
    fixture.love(&[1]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture
        .wait_until(|fixture| fixture.offline.pause_reason() == Some(PauseReason::LowDiskSpace))
        .await;
    assert!(fixture.media_requests(1).is_empty());

    fixture.free_bytes.store(u64::MAX, Ordering::SeqCst);

    fixture.wait_for(1, OfflineState::Ready).await;
}

#[tokio::test]
async fn too_many_requests_pause_the_whole_queue() {
    let mut fixture = Fixture::start_with(|options| options.parallel_count = 1).await;
    fixture
        .server
        .fail_next("GET", "/media/2/", Fault::Status(429, "{}".into()));
    fixture.love(&[1, 2]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;

    fixture
        .wait_until(|fixture| fixture.offline.pause_reason() == Some(PauseReason::RateLimited))
        .await;

    assert_eq!(fixture.state(2), Some(OfflineState::Queued));
    assert_eq!(fixture.state(1), Some(OfflineState::Queued));
    assert!(fixture.media_requests(1).is_empty());
}

#[tokio::test]
async fn a_server_that_keeps_failing_is_given_a_rest() {
    let mut fixture = Fixture::start_with(|options| {
        options.parallel_count = 1;
        options.network_retry = std::time::Duration::from_secs(60);
    })
    .await;
    for _ in 0..5 {
        fixture
            .server
            .fail_next("GET", "trackManifests", Fault::Status(503, "{}".into()));
    }
    fixture.love(&[1, 2, 3, 4, 5]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;

    fixture
        .wait_until(|fixture| fixture.offline.pause_reason() == Some(PauseReason::ServerErrors))
        .await;

    assert_eq!(fixture.server.requests_to("GET", "trackManifests").len(), 3);
}

#[tokio::test]
async fn the_quality_ceiling_applies_to_the_next_download() {
    let mut fixture = Fixture::start().await;
    fixture.offline.set_quality_ceiling("HIGH");
    fixture.love(&[1]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;

    fixture.wait_for(1, OfflineState::Ready).await;

    assert_eq!(fixture.offline.find(1).unwrap().quality, "HIGH");
}
