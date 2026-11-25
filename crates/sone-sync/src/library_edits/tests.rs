use fake_tidal::Fault;
use sone_core::ErrorKind;
use sone_store::{FolderItem, ItemChanges, ROOT_FOLDER_ID};
use tidal_client::tidal_api::OnDupes;

use super::{NewPlaylist, PlaylistItemRef};
use crate::test_support::Fixture;
use crate::{CollectionChanged, CollectionEvent, CollectionKind};

#[tokio::test]
async fn the_chosen_track_leaves_the_playlist() {
    let mut fixture = Fixture::start().await;
    fixture
        .server
        .state()
        .add_playlist("p", "Road", &[10, 20, 30, 20]);
    fixture.sync().await;
    let page = fixture
        .collection
        .client
        .get_playlist_items_page("p", 0, 100)
        .await
        .unwrap();
    let mut displayed_items = page.items.clone();
    displayed_items.sort_by_key(|item| std::cmp::Reverse(item.index));
    displayed_items.retain(|item| item.track.id == 20);
    let chosen_item = &displayed_items[0];

    fixture
        .collection
        .remove_playlist_item(
            "p",
            &PlaylistItemRef {
                index: chosen_item.index,
                track_id: chosen_item.track.id,
                etag: page.etag,
            },
        )
        .await
        .unwrap();

    assert_eq!(fixture.server.state().playlists["p"].items, [10, 20, 30]);
    let playlist = fixture.collection.store().playlist("p").unwrap().unwrap();
    assert_eq!(playlist.number_of_tracks, Some(3));
}

#[tokio::test]
async fn a_removal_from_a_stale_list_is_a_conflict() {
    let fixture = Fixture::start().await;
    fixture
        .server
        .state()
        .add_playlist("p", "Road", &[10, 20, 30]);
    let make_item = |etag| PlaylistItemRef {
        index: 1,
        track_id: 20,
        etag,
    };
    let stale_etag = fixture.server.state().playlists["p"].revision.to_string();
    fixture
        .server
        .state()
        .edit_playlist("p", |playlist| playlist.items.insert(0, 99));

    for etag in [Some(stale_etag), None] {
        let error = fixture
            .collection
            .remove_playlist_item("p", &make_item(etag))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Conflict);
    }
    assert_eq!(
        fixture.server.state().playlists["p"].items,
        [99, 10, 20, 30]
    );
}

#[tokio::test]
async fn a_created_playlist_holds_its_tracks_and_is_listed_at_once() {
    let mut fixture = Fixture::start().await;
    let playlist = fixture
        .collection
        .create_playlist(&NewPlaylist {
            title: "Road".into(),
            ..NewPlaylist::default()
        })
        .await
        .unwrap();
    fixture
        .collection
        .add_tracks(&playlist.uuid, &[10, 20], OnDupes::Add)
        .await
        .unwrap();

    let entries = fixture
        .collection
        .store()
        .folder_entries(ROOT_FOLDER_ID)
        .unwrap();
    assert!(
        matches!(&entries[0].item, FolderItem::Playlist(p) if p.uuid == playlist.uuid && p.number_of_tracks == Some(2))
    );
    assert_eq!(
        fixture.server.state().playlists[&playlist.uuid].items,
        [10, 20]
    );
    fixture.sync().await;
    assert_eq!(
        fixture
            .collection
            .store()
            .folder_entries(ROOT_FOLDER_ID)
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn duplicates_are_refused_until_they_are_skipped() {
    let fixture = Fixture::start().await;
    fixture.server.state().add_playlist("p", "Road", &[10]);

    let error = fixture
        .collection
        .add_tracks("p", &[10, 20], OnDupes::Fail)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Rejected);

    let added_ids = fixture
        .collection
        .add_tracks("p", &[10, 20], OnDupes::Skip)
        .await
        .unwrap();
    assert_eq!(added_ids, [20]);
}

#[tokio::test]
async fn adding_to_a_playlist_missing_from_the_store_still_reports_it_updated() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("p", "Road", &[10]);

    fixture
        .collection
        .add_tracks("p", &[20], OnDupes::Fail)
        .await
        .unwrap();

    let events = fixture.drain_events();
    assert!(matches!(
        events.as_slice(),
        [CollectionEvent::Changed(CollectionChanged {
            kind: CollectionKind::Library,
            changes: ItemChanges { updated_ids, .. },
        })] if updated_ids == &["p".to_string()]
    ));
}

#[tokio::test]
async fn folders_and_playlists_are_edited_in_the_store_and_on_the_server() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("p", "Road", &[]);
    fixture.sync().await;
    let collection = fixture.collection.clone();
    let store = collection.store();

    collection.create_folder("Trips", Some("p")).await.unwrap();
    assert!(store
        .folder_of_playlist("p")
        .unwrap()
        .is_some_and(|id| id != ROOT_FOLDER_ID));
    collection.move_playlist("p", ROOT_FOLDER_ID).await.unwrap();
    let entries = store.folder_entries(ROOT_FOLDER_ID).unwrap();
    let folder_id = entries[0].item.id().to_string();
    collection
        .rename_folder(&folder_id, "Travel")
        .await
        .unwrap();
    collection.move_playlist("p", &folder_id).await.unwrap();
    collection
        .update_playlist("p", "Highway", "Fast", true)
        .await
        .unwrap();

    assert_eq!(store.folder(&folder_id).unwrap().unwrap().name, "Travel");
    assert_eq!(
        store.folder_of_playlist("p").unwrap().as_deref(),
        Some(folder_id.as_str())
    );
    let playlist = store.playlist("p").unwrap().unwrap();
    assert_eq!(
        (playlist.title.as_str(), playlist.is_public),
        ("Highway", true)
    );
    fixture.sync().await;
    let playlist = store.playlist("p").unwrap().unwrap();
    assert_eq!(
        (playlist.title.as_str(), playlist.is_public),
        ("Highway", true)
    );
    assert_eq!(store.folder(&folder_id).unwrap().unwrap().name, "Travel");

    collection.move_playlist("p", ROOT_FOLDER_ID).await.unwrap();
    collection.delete_folder(&folder_id).await.unwrap();
    collection.delete_playlist("p").await.unwrap();
    assert!(store.folder_entries(ROOT_FOLDER_ID).unwrap().is_empty());
    assert!(fixture.server.state().playlists.is_empty());
    assert!(fixture.server.state().folders.is_empty());
}

#[tokio::test]
async fn a_rejected_deletion_leaves_the_playlist_in_place() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("p", "Road", &[]);
    fixture.sync().await;
    fixture
        .server
        .fail_next("DELETE", "/v1/playlists/p", Fault::Status(403, "{}".into()));

    fixture.collection.delete_playlist("p").await.unwrap_err();

    assert!(fixture.collection.store().playlist("p").unwrap().is_some());
}

#[tokio::test]
async fn a_sync_started_before_a_deletion_does_not_revive_the_playlist() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("p", "Road", &[]);
    fixture.sync().await;
    fixture.server.state().add_playlist("q", "Home", &[]);
    let held_reply = fixture.server.hold_next("GET", "playlists/folders");
    let sync = tokio::spawn({
        let collection = fixture.collection.clone();
        async move {
            collection
                .sync(crate::SyncMode::Delta, crate::SyncScope::Library)
                .await
        }
    });
    fixture
        .server
        .wait_for_request("GET", "playlists/folders")
        .await;

    fixture.collection.delete_playlist("p").await.unwrap();
    held_reply.release();
    sync.await.unwrap().unwrap();

    assert!(fixture.collection.store().playlist("p").unwrap().is_none());
}
