use fake_tidal::{make_image_bytes, FakeAlbum, Fault};
use sone_store::{CoverKey, OfflineCollection, OfflineState};

use super::fixture::Fixture;
use crate::PauseReason;

fn image_path(cover_id: &str, size: u32) -> String {
    format!("/images/{}/{size}x{size}.jpg", cover_id.replace('-', "/"))
}

async fn enable_playlist(fixture: &mut Fixture, items: &[u64]) -> OfflineCollection {
    fixture.server.state().add_playlist("p", "Road", items);
    let playlist = OfflineCollection::Playlist("p".into());
    fixture.enable(playlist.clone()).await;
    playlist
}

async fn wait_for_cover_error(fixture: &mut Fixture, track_id: u64) {
    fixture
        .wait_until(|fixture| {
            let snapshot = fixture.offline.snapshot().unwrap();
            let status = snapshot.tracks.get(&track_id);
            status.is_some_and(|status| status.is_cover_missing && status.error.is_some())
        })
        .await;
}

async fn wait_for_covers(fixture: &mut Fixture, count: usize) {
    fixture
        .wait_until(|fixture| {
            let rows = fixture.collection.store().offline_cover_files().unwrap();
            let files = fixture
                .list_cover_files()
                .iter()
                .filter(|path| path.extension().is_none())
                .count();
            rows.len() == count && files == count && fixture.list_cover_gaps().0.is_empty()
        })
        .await;
}

#[tokio::test]
async fn a_downloaded_playlist_keeps_its_covers_and_the_tracks_of_an_album_share_one() {
    let mut fixture = Fixture::start().await;
    enable_playlist(&mut fixture, &[1, 2, 3]).await;
    for id in [1, 2, 3] {
        fixture.wait_for(id, OfflineState::Ready).await;
    }

    wait_for_covers(&mut fixture, 8).await;

    for (cover_id, size) in [
        ("cv-101", 160),
        ("cv-101", 640),
        ("cv-101", 1280),
        ("cv-102", 160),
        ("cv-102", 640),
        ("cv-102", 1280),
        ("pl-p", 160),
        ("pl-p", 640),
    ] {
        let bytes = fixture.read_cover(cover_id, size).unwrap();
        assert_eq!(bytes, make_image_bytes(&image_path(cover_id, size)));
        assert_eq!(
            fixture
                .server
                .requests_to("GET", &image_path(cover_id, size))
                .len(),
            1
        );
    }
    assert_eq!(fixture.server.requests_to("GET", "/images/").len(), 8);
    assert_eq!(fixture.list_cover_gaps(), (vec![], vec![]));
}

#[tokio::test]
async fn cover_files_are_encrypted_and_named_by_a_hash() {
    let mut fixture = Fixture::start().await;
    enable_playlist(&mut fixture, &[1]).await;
    wait_for_covers(&mut fixture, 5).await;

    for path in fixture.list_cover_files() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name.len(), 32, "{name}");
        assert!(name.chars().all(|c| c.is_ascii_hexdigit()));
        let bytes = std::fs::read(&path).unwrap();
        assert!(!bytes.starts_with(b"\x89PNG"));
        assert!(!bytes.windows(4).any(|window| window == b"/cv/"));
    }
}

#[tokio::test]
async fn an_album_keeps_its_cover_in_the_sizes_of_its_header_and_banner() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().albums.insert(
        7,
        FakeAlbum {
            title: "Album".into(),
            track_ids: vec![1, 2],
        },
    );
    fixture.enable(OfflineCollection::Album(7)).await;

    wait_for_covers(&mut fixture, 3).await;

    for size in [160, 640, 1280] {
        assert!(fixture.read_cover("cv-7", size).is_some(), "{size}");
    }
    assert_eq!(fixture.server.requests_to("GET", "/images/").len(), 3);
}

#[tokio::test]
async fn a_download_is_not_complete_before_its_covers_are_stored() {
    let mut fixture = Fixture::start().await;
    let held_reply = fixture.server.hold_next("GET", &image_path("pl-p", 640));
    let playlist = enable_playlist(&mut fixture, &[1]).await;

    fixture.wait_for(1, OfflineState::Ready).await;
    fixture
        .wait_until(|fixture| fixture.list_cover_files().len() == 4)
        .await;

    assert_eq!(fixture.list_cover_gaps(), (vec![], vec![playlist]));
    assert!(fixture.read(1).is_ok());

    held_reply.release();
    wait_for_covers(&mut fixture, 5).await;
    assert_eq!(fixture.list_cover_gaps(), (vec![], vec![]));
}

#[tokio::test]
async fn a_failed_cover_is_retried_and_the_finished_audio_stays() {
    let mut fixture = Fixture::start().await;
    let path = image_path("cv-101", 160);
    fixture
        .server
        .fail_next("GET", &path, Fault::Status(500, "{}".into()));
    enable_playlist(&mut fixture, &[1]).await;
    fixture.wait_for(1, OfflineState::Ready).await;
    wait_for_cover_error(&mut fixture, 1).await;

    let status = fixture.offline.snapshot().unwrap().tracks[&1].clone();
    assert!(status.error.unwrap().contains("500"));
    assert_eq!(status.state, OfflineState::Ready);
    assert!(fixture.read(1).is_ok());
    let audio_request_count = fixture.media_requests(1).len();

    let key = CoverKey {
        cover_id: "cv-101".into(),
        size: 160,
    };
    fixture
        .collection
        .store()
        .fail_offline_cover(&key, "retry now", 0)
        .unwrap();
    fixture.offline.context.wake_signal.notify_one();
    wait_for_covers(&mut fixture, 5).await;

    assert_eq!(fixture.server.requests_to("GET", &path).len(), 2);
    assert_eq!(fixture.media_requests(1).len(), audio_request_count);
}

#[tokio::test]
async fn a_cover_lost_with_the_connection_is_fetched_again_without_stopping_the_audio() {
    let mut fixture = Fixture::start_with(|options| options.track_retry_secs = 0).await;
    let path = image_path("cv-101", 160);
    fixture
        .server
        .fail_next("GET", &path, Fault::DropBeforeApply);
    enable_playlist(&mut fixture, &[1, 3]).await;

    for id in [1, 3] {
        fixture.wait_for(id, OfflineState::Ready).await;
    }
    wait_for_covers(&mut fixture, 8).await;

    assert_eq!(fixture.server.requests_to("GET", &path).len(), 2);
    assert_eq!(fixture.offline.pause_reason(), None::<PauseReason>);
}

#[tokio::test]
async fn the_last_user_of_a_cover_takes_its_file_along() {
    let mut fixture = Fixture::start().await;
    let playlist = enable_playlist(&mut fixture, &[1, 3]).await;
    wait_for_covers(&mut fixture, 8).await;

    fixture
        .server
        .state()
        .edit_playlist("p", |playlist| playlist.items = vec![1]);
    fixture.sync().await;
    wait_for_covers(&mut fixture, 5).await;
    assert!(fixture.read_cover("cv-101", 160).is_some());
    assert!(fixture.read_cover("cv-102", 160).is_none());

    fixture.collection.disable_offline(&playlist).unwrap();
    fixture
        .wait_until(|fixture| fixture.list_cover_files().is_empty())
        .await;
    assert!(fixture.read_cover("cv-101", 160).is_none());
}

#[tokio::test]
async fn the_cleanup_of_track_files_leaves_the_covers_alone() {
    let mut fixture = Fixture::start().await;
    enable_playlist(&mut fixture, &[1]).await;
    fixture.wait_for(1, OfflineState::Ready).await;
    wait_for_covers(&mut fixture, 5).await;

    fixture.restart().await;
    fixture.sync().await;
    fixture.collection.disable_all_offline().ok();
    fixture.stop_queue().await;

    assert_eq!(fixture.list_cover_files().len(), 5);
    assert_eq!(fixture.list_files().len(), 1);
}

#[tokio::test]
async fn unknown_cover_files_are_removed_at_startup_and_a_lost_one_is_fetched_again() {
    let mut fixture = Fixture::start().await;
    enable_playlist(&mut fixture, &[1]).await;
    wait_for_covers(&mut fixture, 5).await;
    fixture.stop_queue().await;
    let covers = fixture.options.directory.join("covers");
    std::fs::remove_file(&fixture.list_cover_files()[0]).unwrap();
    std::fs::write(covers.join("0".repeat(32)), "stray").unwrap();
    std::fs::write(covers.join(format!("{}.0123.part", "1".repeat(32))), "half").unwrap();

    fixture.restart().await;
    fixture.sync().await;

    wait_for_covers(&mut fixture, 5).await;
    assert!(!covers.join("0".repeat(32)).exists());
    assert!(fixture
        .list_cover_files()
        .iter()
        .all(|path| path.extension().is_none()));
    assert_eq!(fixture.server.requests_to("GET", "/images/").len(), 6);
}

#[tokio::test]
async fn an_answer_that_is_not_an_image_is_not_stored() {
    let mut fixture = Fixture::start().await;
    let path = image_path("cv-101", 160);
    fixture.server.fail_next(
        "GET",
        &path,
        Fault::Status(200, "<html>sign in</html>".into()),
    );
    enable_playlist(&mut fixture, &[1]).await;
    wait_for_cover_error(&mut fixture, 1).await;

    assert!(!fixture.has_cover("cv-101", 160));
    let status = fixture.offline.snapshot().unwrap().tracks[&1].clone();
    assert!(status.error.unwrap().contains("not send an image"));
}

#[tokio::test]
async fn a_cover_the_server_does_not_have_does_not_hold_back_the_download() {
    let mut fixture = Fixture::start().await;
    let path = image_path("cv-101", 160);
    fixture
        .server
        .fail_next("GET", &path, Fault::Status(404, "{}".into()));
    let playlist = enable_playlist(&mut fixture, &[1]).await;
    fixture.wait_for(1, OfflineState::Ready).await;

    wait_for_covers(&mut fixture, 4).await;

    assert_eq!(fixture.list_cover_gaps(), (vec![], vec![]));
    assert!(!fixture.has_cover("cv-101", 160));
    assert_eq!(fixture.server.requests_to("GET", &path).len(), 1);
    assert!(fixture
        .collection
        .store()
        .offline_collections()
        .unwrap()
        .contains(&playlist));
}

#[tokio::test]
async fn a_cover_the_server_keeps_refusing_is_given_up_after_a_few_attempts() {
    let mut fixture = Fixture::start_with(|options| options.track_retry_secs = 0).await;
    let path = image_path("cv-101", 160);
    for _ in 0..5 {
        fixture
            .server
            .fail_next("GET", &path, Fault::Status(403, "{}".into()));
    }
    enable_playlist(&mut fixture, &[1]).await;
    fixture.wait_for(1, OfflineState::Ready).await;

    wait_for_covers(&mut fixture, 4).await;

    assert_eq!(fixture.list_cover_gaps(), (vec![], vec![]));
    assert_eq!(fixture.server.requests_to("GET", &path).len(), 5);
}

#[tokio::test]
async fn a_damaged_cover_file_is_dropped_and_fetched_again() {
    let mut fixture = Fixture::start().await;
    let path = image_path("cv-101", 160);
    enable_playlist(&mut fixture, &[1]).await;
    wait_for_covers(&mut fixture, 5).await;
    for file in fixture.list_cover_files() {
        std::fs::write(file, "damaged").unwrap();
    }

    assert!(fixture.read_cover("cv-101", 160).is_none());

    fixture
        .wait_until(|fixture| fixture.read_cover("cv-101", 160).is_some())
        .await;
    assert_eq!(fixture.server.requests_to("GET", &path).len(), 2);
}

#[tokio::test]
async fn a_changed_cover_replaces_the_old_one_once_it_is_stored() {
    let mut fixture = Fixture::start().await;
    enable_playlist(&mut fixture, &[1]).await;
    wait_for_covers(&mut fixture, 5).await;
    let held_reply = fixture.server.hold_next("GET", &image_path("cv-50", 160));
    fixture.server.state().albums.insert(
        50,
        FakeAlbum {
            title: "Moved".into(),
            track_ids: vec![1],
        },
    );
    fixture
        .server
        .state()
        .edit_playlist("p", |playlist| playlist.items = vec![1, 3]);

    fixture.sync().await;
    fixture
        .wait_until(|fixture| fixture.list_cover_files().len() == 10)
        .await;

    assert!(fixture.has_cover("cv-101", 160));
    assert_eq!(fixture.list_cover_gaps(), (vec![], vec![]));

    held_reply.release();
    fixture
        .wait_until(|fixture| !fixture.has_cover("cv-101", 160))
        .await;
    wait_for_covers(&mut fixture, 8).await;
    assert!(fixture.has_cover("cv-50", 160));
}

#[tokio::test]
async fn a_size_that_is_not_stored_is_read_from_the_nearest_larger_one_or_else_the_nearest_smaller()
{
    let mut fixture = Fixture::start().await;
    enable_playlist(&mut fixture, &[1]).await;
    fixture.wait_for(1, OfflineState::Ready).await;
    wait_for_covers(&mut fixture, 5).await;

    let stored = |size| make_image_bytes(&image_path("pl-p", size));
    assert_eq!(fixture.read_nearest_cover("pl-p", 160), Some(stored(160)));
    assert_eq!(fixture.read_nearest_cover("pl-p", 320), Some(stored(640)));
    assert_eq!(fixture.read_nearest_cover("pl-p", 1280), Some(stored(640)));
    assert_eq!(
        fixture.read_nearest_cover("cv-101", 320),
        Some(make_image_bytes(&image_path("cv-101", 640)))
    );
    assert!(fixture.read_nearest_cover("other", 160).is_none());
    assert!(fixture.read_cover("pl-p", 320).is_none());
}

#[tokio::test]
async fn a_damaged_cover_file_is_replaced_by_the_next_stored_size() {
    let mut fixture = Fixture::start().await;
    enable_playlist(&mut fixture, &[1]).await;
    wait_for_covers(&mut fixture, 5).await;
    let key = CoverKey {
        cover_id: "cv-101".into(),
        size: 640,
    };
    let file_id = fixture
        .collection
        .store()
        .offline_cover_file(&key)
        .unwrap()
        .unwrap();
    let path = fixture.options.directory.join("covers").join(file_id);
    std::fs::write(path, "damaged").unwrap();

    assert_eq!(
        fixture.read_nearest_cover("cv-101", 640),
        Some(make_image_bytes(&image_path("cv-101", 1280)))
    );
}
