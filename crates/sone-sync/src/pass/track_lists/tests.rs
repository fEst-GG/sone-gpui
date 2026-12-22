use fake_tidal::{FakeAlbum, Fault};
use sone_core::ErrorKind;
use sone_store::{ItemChanges, OfflineCollection};

use crate::test_support::Fixture;
use crate::{CollectionChanged, CollectionEvent, CollectionKind, SyncMode, SyncScope, SyncTrigger};

fn make_playlist() -> OfflineCollection {
    OfflineCollection::Playlist("p".into())
}

fn make_change(changes: ItemChanges) -> CollectionEvent {
    CollectionEvent::Changed(CollectionChanged {
        kind: CollectionKind::TrackLists,
        changes,
    })
}

fn make_update(id: &str) -> CollectionEvent {
    make_change(ItemChanges {
        updated_ids: vec![id.into()],
        ..ItemChanges::default()
    })
}

fn list_ids(fixture: &Fixture, collection: &OfflineCollection) -> Vec<u64> {
    let list = fixture.collection.store().track_list(collection).unwrap();
    let tracks = list.map(|list| list.tracks).unwrap_or_default();
    tracks.iter().map(|track| track.track_id).collect()
}

async fn sync_lists(fixture: &mut Fixture) -> Vec<CollectionEvent> {
    fixture
        .collection
        .sync(SyncMode::Delta, SyncScope::TrackLists)
        .await
        .unwrap();
    fixture.drain_events()
}

#[tokio::test]
async fn an_enabled_playlist_is_read_at_once_and_followed_when_it_changes() {
    let mut fixture = Fixture::start().await;
    let items: Vec<u64> = (1..=150).collect();
    fixture.server.state().add_playlist("p", "Road", &items);
    fixture.server.state().video_ids.push(150);
    fixture.sync().await;

    fixture.collection.enable_offline(&make_playlist()).unwrap();
    assert_eq!(
        fixture.drain_events(),
        vec![make_change(ItemChanges {
            added_ids: vec!["p".into()],
            ..ItemChanges::default()
        })]
    );
    assert_eq!(
        fixture.scheduler.take_triggers(),
        vec![SyncTrigger::EditSettled(SyncScope::TrackLists)]
    );
    assert_eq!(sync_lists(&mut fixture).await, vec![make_update("p")]);
    assert_eq!(list_ids(&fixture, &make_playlist()), items);
    let store = fixture.collection.store();
    let list = store.track_list(&make_playlist()).unwrap().unwrap();
    assert_eq!(list.header["title"], "Road");
    assert_eq!(list.tracks[0].item["title"], "tracks 1");
    assert!(list.tracks[149].is_video && !list.tracks[148].is_video);

    fixture
        .server
        .state()
        .edit_playlist("p", |playlist| playlist.items = vec![7]);
    let events = fixture.sync().await;

    assert!(events.contains(&make_update("p")));
    assert_eq!(list_ids(&fixture, &make_playlist()), [7]);
}

#[tokio::test]
async fn an_unchanged_library_playlist_costs_no_request() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("p", "Road", &[1]);
    fixture.collection.enable_offline(&make_playlist()).unwrap();
    fixture.sync().await;
    fixture.server.clear_requests();

    let events = fixture.sync().await;

    assert_eq!(events, vec![CollectionEvent::Synced]);
    assert!(fixture
        .server
        .requests_to("GET", "/v1/playlists")
        .is_empty());
}

#[tokio::test]
async fn a_playlist_outside_the_library_is_followed_too() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("p", "Editorial", &[1]);
    fixture
        .server
        .state()
        .edit_playlist("p", |playlist| playlist.folder_id = "elsewhere".into());
    fixture.collection.enable_offline(&make_playlist()).unwrap();
    fixture.sync().await;
    fixture
        .server
        .state()
        .edit_playlist("p", |playlist| playlist.items.push(2));

    assert!(fixture.sync().await.contains(&make_update("p")));
    assert_eq!(list_ids(&fixture, &make_playlist()), [1, 2]);

    fixture.server.clear_requests();
    fixture.sync().await;
    assert_eq!(fixture.server.requests_to("GET", "/items").len(), 0);
}

#[tokio::test]
async fn a_playlist_deleted_elsewhere_is_disabled() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("p", "Road", &[1]);
    fixture.collection.enable_offline(&make_playlist()).unwrap();
    fixture.sync().await;
    fixture.server.state().playlists.remove("p");

    let events = fixture.sync().await;

    assert!(events.contains(&make_change(ItemChanges {
        removed_ids: vec!["p".into()],
        ..ItemChanges::default()
    })));
    let store = fixture.collection.store();
    assert!(store.offline_collections().unwrap().is_empty());
}

#[tokio::test]
async fn an_unreadable_list_keeps_the_stored_one_and_the_others_are_read() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("p", "Road", &[1]);
    fixture.server.state().albums.insert(
        7,
        FakeAlbum {
            title: "Album".into(),
            track_ids: vec![5, 6],
        },
    );
    fixture.collection.enable_offline(&make_playlist()).unwrap();
    fixture.sync().await;
    let album = OfflineCollection::Album(7);
    fixture.collection.enable_offline(&album).unwrap();
    fixture
        .server
        .state()
        .edit_playlist("p", |playlist| playlist.items.push(2));
    fixture
        .server
        .fail_next("GET", "/playlists/p/items", Fault::Status(500, "{}".into()));

    let error = fixture
        .collection
        .sync(SyncMode::Delta, SyncScope::All)
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Server);
    assert_eq!(list_ids(&fixture, &make_playlist()), [1]);
    assert_eq!(list_ids(&fixture, &album), [5, 6]);

    fixture.sync().await;
    assert_eq!(list_ids(&fixture, &make_playlist()), [1, 2]);
}

#[tokio::test]
async fn an_album_is_read_once_and_again_on_a_full_sync() {
    let mut fixture = Fixture::start().await;
    let album = OfflineCollection::Album(7);
    let track_ids: Vec<u64> = (1..=120).collect();
    fixture.server.state().albums.insert(
        7,
        FakeAlbum {
            title: "Album".into(),
            track_ids: track_ids.clone(),
        },
    );
    fixture.collection.enable_offline(&album).unwrap();
    fixture.sync().await;
    assert_eq!(list_ids(&fixture, &album), track_ids);
    fixture.server.clear_requests();
    fixture.sync().await;
    assert!(fixture.server.requests_to("GET", "/albums").is_empty());

    fixture.server.state().albums.clear();
    fixture
        .collection
        .sync(SyncMode::Full, SyncScope::TrackLists)
        .await
        .unwrap();

    assert_eq!(list_ids(&fixture, &album), track_ids);
}

#[tokio::test]
async fn a_successful_sync_proves_the_session() {
    let mut fixture = Fixture::start().await;
    let read_time = |fixture: &Fixture| {
        let store = fixture.collection.store();
        store.session_verified_at_secs().unwrap()
    };
    fixture
        .server
        .fail_next("GET", "favorites/ids", Fault::Status(500, "{}".into()));
    let result = fixture
        .collection
        .sync(SyncMode::Delta, SyncScope::All)
        .await;
    assert!(result.is_err());
    fixture.drain_events();
    assert!(sync_lists(&mut fixture).await.is_empty());
    assert_eq!(read_time(&fixture), 0);

    fixture.sync().await;

    assert!(read_time(&fixture) > 0);
}

#[tokio::test]
async fn every_subscriber_receives_every_event() {
    let mut fixture = Fixture::start().await;
    let mut other_events = fixture.collection.subscribe();
    drop(fixture.collection.subscribe());
    fixture.server.state().like("tracks", 7);

    let events = fixture.sync().await;

    let other_events: Vec<CollectionEvent> =
        std::iter::from_fn(|| other_events.try_recv().ok()).collect();
    assert_eq!(events.len(), 2);
    assert_eq!(other_events, events);
}

#[tokio::test]
async fn an_album_with_unavailable_tracks_is_read_by_window() {
    let mut fixture = Fixture::start().await;
    let items: Vec<u64> = (1..=250).collect();
    fixture.server.state().albums.insert(
        7,
        FakeAlbum {
            title: "Album".into(),
            track_ids: items,
        },
    );
    fixture.server.state().unavailable_track_ids = [3].into_iter().chain(101..=200).collect();
    let album = OfflineCollection::Album(7);
    fixture.collection.enable_offline(&album).unwrap();

    fixture.sync().await;

    let expected_ids: Vec<u64> = (1..=100).chain(201..=250).filter(|id| *id != 3).collect();
    assert_eq!(list_ids(&fixture, &album), expected_ids);
    let offsets = fixture.server.requested_offsets("/albums/7/tracks");
    assert_eq!(offsets, ["0", "100", "200"]);
}

#[tokio::test]
async fn a_playlist_with_unavailable_tracks_is_read_by_window() {
    let mut fixture = Fixture::start().await;
    let items: Vec<u64> = (1..=250).collect();
    fixture.server.state().add_playlist("p", "Road", &items);
    fixture.server.state().unavailable_track_ids = [3].into_iter().chain(101..=200).collect();
    fixture.collection.enable_offline(&make_playlist()).unwrap();

    fixture.sync().await;

    let expected_ids: Vec<u64> = (1..=100).chain(201..=250).filter(|id| *id != 3).collect();
    assert_eq!(list_ids(&fixture, &make_playlist()), expected_ids);
    let offsets = fixture.server.requested_offsets("/playlists/p/items");
    assert_eq!(offsets, ["0", "100", "200"]);
}
