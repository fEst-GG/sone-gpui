use fake_tidal::{FakeAlbum, Fault};
use sone_store::{OfflineCollection, OfflineState};
use sone_sync::{SyncMode, SyncScope};
use tidal_client::tidal_api::FavoriteKind;

use super::fixture::Fixture;

#[tokio::test]
async fn nothing_is_downloaded_before_a_collection_is_enabled() {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1]).await;
    assert_eq!(fixture.state(1), None);

    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.wait_for(1, OfflineState::Ready).await;

    assert!(fixture.read(1).unwrap() == fixture.server.state().media(1).bytes());
    let media = fixture.offline.find(1).unwrap();
    assert_eq!(media.quality, "LOSSLESS");
    assert_eq!(media.codec.as_deref(), Some("FLAC"));
    assert_eq!(
        (media.bit_depth, media.sample_rate),
        (Some(16), Some(44_100))
    );
    assert_eq!(media.normalization.track_replay_gain, Some(-6.5));
    assert_eq!(media.normalization.album_peak_amplitude, Some(1.0));
}

#[tokio::test]
async fn a_track_loved_elsewhere_is_downloaded_after_the_sync() {
    let mut fixture = Fixture::start().await;
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.server.state().like("tracks", 5);

    fixture.sync().await;

    fixture.wait_for(5, OfflineState::Ready).await;
    let requests = fixture.media_requests(5);
    assert!(requests
        .iter()
        .all(|request| request.header("authorization").is_none()));
}

#[tokio::test]
async fn an_unloved_track_is_deleted_unless_an_enabled_playlist_holds_it() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("p", "Road", &[2]);
    fixture.love(&[1, 2]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture
        .enable(OfflineCollection::Playlist("p".into()))
        .await;
    fixture.wait_for(1, OfflineState::Ready).await;
    fixture.wait_for(2, OfflineState::Ready).await;
    assert_eq!(fixture.list_files().len(), 2);

    fixture.server.state().unlike("tracks", 1);
    fixture.server.state().unlike("tracks", 2);
    fixture.sync().await;
    fixture
        .wait_until(|fixture| fixture.list_files().len() == 1)
        .await;

    assert_eq!(fixture.state(1), None);
    assert!(fixture.read(2).is_ok());

    fixture
        .server
        .state()
        .edit_playlist("p", |playlist| playlist.items = vec![3]);
    fixture.sync().await;
    fixture.wait_for(3, OfflineState::Ready).await;
    fixture
        .wait_until(|fixture| fixture.list_files().len() == 1)
        .await;
    assert!(fixture.read(2).is_err());
}

#[tokio::test]
async fn an_album_is_downloaded_and_deleted_with_its_toggle() {
    let mut fixture = Fixture::start().await;
    let album = OfflineCollection::Album(7);
    fixture.server.state().albums.insert(
        7,
        FakeAlbum {
            title: "Album".into(),
            track_ids: vec![1, 2, 3],
        },
    );
    fixture.enable(album.clone()).await;
    for id in [1, 2, 3] {
        fixture.wait_for(id, OfflineState::Ready).await;
    }

    fixture.collection.disable_offline(&album).unwrap();

    fixture
        .wait_until(|fixture| fixture.list_files().is_empty())
        .await;
    assert!(fixture
        .collection
        .store()
        .offline_tracks()
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn removing_everything_stops_the_downloads_and_empties_the_directory() {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1, 2, 3, 4]).await;
    let held_reply = fixture.server.hold_next("GET", "/2.mp4");
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.server.wait_for_request("GET", "/2.mp4").await;

    fixture.collection.disable_all_offline().unwrap();

    fixture
        .wait_until(|fixture| {
            let store = fixture.collection.store();
            store.offline_tracks().unwrap().is_empty() && fixture.list_files().is_empty()
        })
        .await;
    drop(held_reply);
}

#[tokio::test]
async fn a_restart_continues_a_partial_download() {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1]).await;
    let held_reply = fixture.server.hold_next("GET", "/4.mp4");
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.server.wait_for_request("GET", "/4.mp4").await;
    fixture.stop_queue().await;
    drop(held_reply);
    fixture.server.clear_requests();
    fixture.server.state().media_token = "t1".into();

    fixture.restart().await;
    fixture.wait_for(1, OfflineState::Ready).await;

    let paths: Vec<String> = fixture
        .media_requests(1)
        .into_iter()
        .map(|request| request.path)
        .collect();
    assert_eq!(paths, ["/media/1/FLAC/3.mp4", "/media/1/FLAC/4.mp4"]);
    assert!(fixture.read(1).unwrap() == fixture.server.state().media(1).bytes());
    assert_eq!(fixture.list_files().len(), 1);
}

#[tokio::test]
async fn a_partial_download_of_another_quality_starts_over() {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1]).await;
    let held_reply = fixture.server.hold_next("GET", "/4.mp4");
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.server.wait_for_request("GET", "/4.mp4").await;
    fixture.stop_queue().await;
    drop(held_reply);
    fixture.options.quality_ceiling = "HIGH".into();

    fixture.restart().await;
    fixture.wait_for(1, OfflineState::Ready).await;

    assert_eq!(fixture.offline.find(1).unwrap().quality, "HIGH");
    assert!(fixture.read(1).unwrap() == fixture.server.state().media(1).bytes());
    assert_eq!(fixture.list_files().len(), 1);
}

#[tokio::test]
async fn the_file_of_a_removal_the_server_refuses_is_kept() {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.wait_for(1, OfflineState::Ready).await;
    fixture.server.clear_requests();
    fixture.server.fail_next(
        "DELETE",
        "favorites/tracks",
        Fault::Status(500, "{}".into()),
    );
    let held_reply = fixture.server.hold_next("DELETE", "favorites/tracks");
    let edit = tokio::spawn({
        let collection = fixture.collection.clone();
        async move {
            collection
                .set_favorite(FavoriteKind::Track, "1", None, false)
                .await
        }
    });
    fixture
        .server
        .wait_for_request("DELETE", "favorites/tracks")
        .await;
    fixture.love(&[2]).await;
    fixture.wait_for(2, OfflineState::Ready).await;
    assert!(fixture.read(1).is_ok());

    held_reply.release();
    assert!(edit.await.unwrap().is_err());
    fixture.love(&[3]).await;
    fixture.wait_for(3, OfflineState::Ready).await;

    assert!(fixture.read(1).is_ok());
    assert!(fixture.media_requests(1).is_empty());
}

#[tokio::test]
async fn files_nothing_refers_to_and_tracks_without_a_file_are_repaired_at_startup() {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1, 2]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.wait_for(1, OfflineState::Ready).await;
    fixture.wait_for(2, OfflineState::Ready).await;
    fixture.stop_queue().await;
    let track = fixture.collection.store().offline_track(1).unwrap();
    let missing_path = fixture
        .options
        .directory
        .join(track.unwrap().file_id.unwrap());
    std::fs::remove_file(missing_path).unwrap();
    let orphan_path = fixture.options.directory.join("orphan.part");
    std::fs::write(&orphan_path, "x").unwrap();

    fixture.restart().await;
    fixture
        .wait_until(|fixture| !orphan_path.exists() && fixture.read(1).is_ok())
        .await;

    assert_eq!(fixture.list_files().len(), 2);
}

#[tokio::test]
async fn an_unchanged_collection_is_reconciled_without_any_work() {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.wait_for(1, OfflineState::Ready).await;
    let files = fixture.list_files();
    fixture.server.clear_requests();

    fixture.restart().await;
    fixture.sync().await;
    fixture.love(&[2]).await;
    fixture.wait_for(2, OfflineState::Ready).await;

    assert!(fixture.media_requests(1).is_empty());
    assert!(fixture.list_files().contains(&files[0]));
}

#[tokio::test]
async fn the_file_of_a_removal_lost_in_a_crash_is_kept_until_a_sync_confirms_it() {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.wait_for(1, OfflineState::Ready).await;
    fixture.server.clear_requests();
    fixture
        .server
        .fail_next("DELETE", "favorites/tracks", Fault::DropBeforeApply);
    fixture
        .collection
        .set_favorite(FavoriteKind::Track, "1", None, false)
        .await
        .unwrap_err();

    fixture.restart().await;
    fixture.http.block("no route");
    let offline_sync = fixture
        .collection
        .sync(SyncMode::Delta, SyncScope::All)
        .await;
    assert!(offline_sync.is_err());
    fixture.connect();
    fixture.love(&[2]).await;
    fixture.wait_for(2, OfflineState::Ready).await;
    assert!(fixture.read(1).is_ok());
    assert!(fixture.media_requests(1).is_empty());
}

#[tokio::test]
async fn without_the_library_database_no_file_is_touched() {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.wait_for(1, OfflineState::Ready).await;

    fixture.lose_database().await;

    assert_eq!(fixture.list_files().len(), 1);
}
