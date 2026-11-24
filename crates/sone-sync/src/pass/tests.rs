use fake_tidal::Fault;
use sone_core::ErrorKind;
use sone_store::{FolderItem, ItemChanges, ROOT_FOLDER_ID};
use tidal_client::tidal_api::FavoriteKind;

use crate::test_support::Fixture;
use crate::{CollectionChanged, CollectionEvent, CollectionKind, SyncMode, SyncScope};

fn make_favorite_change(kind: FavoriteKind, changes: ItemChanges) -> CollectionEvent {
    CollectionEvent::Changed(CollectionChanged {
        kind: CollectionKind::Favorites(kind),
        changes,
    })
}

fn make_library_change(changes: ItemChanges) -> CollectionEvent {
    CollectionEvent::Changed(CollectionChanged {
        kind: CollectionKind::Library,
        changes,
    })
}

fn list_titles(fixture: &Fixture, folder_id: &str) -> Vec<String> {
    fixture
        .collection
        .store()
        .folder_entries(folder_id)
        .unwrap()
        .into_iter()
        .map(|entry| match entry.item {
            FolderItem::Folder(folder) => folder.name,
            FolderItem::Playlist(playlist) => playlist.title,
        })
        .collect()
}

#[tokio::test]
async fn a_like_and_an_unlike_made_elsewhere_are_detected() {
    let mut fixture = Fixture::start().await;
    for kind in ["tracks", "albums", "artists", "videos"] {
        fixture.server.state().like(kind, 7);
    }
    fixture.sync().await;

    for (kind, name) in [
        (FavoriteKind::Track, "tracks"),
        (FavoriteKind::Album, "albums"),
        (FavoriteKind::Artist, "artists"),
        (FavoriteKind::Video, "videos"),
    ] {
        fixture.server.state().like(name, 8);
        fixture.server.state().unlike(name, 7);
        let events = fixture.sync().await;
        let changes = ItemChanges {
            added_ids: vec!["8".into()],
            removed_ids: vec!["7".into()],
            ..ItemChanges::default()
        };
        assert_eq!(
            events,
            vec![make_favorite_change(kind, changes), CollectionEvent::Synced]
        );
        let favorites = fixture.collection.store().favorites(kind).unwrap();
        assert_eq!(favorites.len(), 1);
        assert_eq!(favorites[0].item["id"], 8);
        assert!(!favorites[0].added_at.is_empty());
    }
}

#[tokio::test]
async fn mixes_are_synced_from_their_list() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().mixes.push(("a".into(), 1));
    fixture.sync().await;
    fixture.server.state().mixes = vec![("b".into(), 2)];

    let events = fixture.sync().await;

    let changes = ItemChanges {
        added_ids: vec!["b".into()],
        removed_ids: vec!["a".into()],
        ..ItemChanges::default()
    };
    assert_eq!(
        events,
        vec![
            make_favorite_change(FavoriteKind::Mix, changes),
            CollectionEvent::Synced
        ]
    );
}

#[tokio::test]
async fn an_unchanged_collection_costs_one_request_per_list() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    fixture.server.state().add_playlist("p", "Road", &[1]);
    fixture.sync().await;
    fixture.server.clear_requests();

    let events = fixture.sync().await;

    assert_eq!(events, vec![CollectionEvent::Synced]);
    let paths: Vec<String> = fixture
        .server
        .requests()
        .into_iter()
        .map(|request| request.path)
        .collect();
    assert_eq!(
        paths,
        vec![
            "/v1/users/1/favorites/ids",
            "/v2/favorites/mixes",
            "/v2/my-collection/playlists/folders",
        ]
    );
}

#[tokio::test]
async fn the_lists_are_read_when_the_ids_are_unavailable() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    fixture.sync().await;
    fixture.server.state().like("tracks", 8);
    fixture.server.state().unlike("tracks", 7);
    fixture
        .server
        .fail_next("GET", "favorites/ids", Fault::Status(404, "{}".into()));

    fixture.sync().await;

    let ids = fixture
        .collection
        .store()
        .favorite_ids(FavoriteKind::Track)
        .unwrap();
    assert_eq!(ids, ["8".to_string()].into());
}

#[tokio::test]
async fn playlists_created_renamed_and_deleted_elsewhere_are_detected() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("a", "A", &[]);
    fixture.server.state().add_playlist("b", "B", &[]);
    fixture.sync().await;
    {
        let mut state = fixture.server.state();
        state.playlists.remove("a");
        state.edit_playlist("b", |playlist| playlist.title = "Renamed".into());
        state.add_playlist("c", "C", &[]);
    }

    let events = fixture.sync().await;

    assert_eq!(
        events,
        vec![
            make_library_change(ItemChanges {
                added_ids: vec!["c".into()],
                removed_ids: vec!["a".into()],
                updated_ids: vec!["b".into()],
            }),
            CollectionEvent::Synced
        ]
    );
    assert_eq!(list_titles(&fixture, ROOT_FOLDER_ID), ["C", "Renamed"]);
}

#[tokio::test]
async fn every_page_of_a_long_library_is_read() {
    let mut fixture = Fixture::start().await;
    for index in 0..120 {
        fixture
            .server
            .state()
            .add_playlist(&format!("p{index}"), &format!("{index}"), &[]);
    }

    fixture.sync().await;

    assert_eq!(list_titles(&fixture, ROOT_FOLDER_ID).len(), 120);
}

#[tokio::test]
async fn a_playlist_moved_into_a_folder_elsewhere_is_updated() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("a", "A", &[]);
    fixture
        .server
        .state()
        .folders
        .insert("f".into(), fake_tidal::FakeFolder { name: "F".into() });
    fixture.sync().await;
    fixture
        .server
        .state()
        .edit_playlist("a", |playlist| playlist.folder_id = "f".into());

    let events = fixture.sync().await;

    assert_eq!(
        events,
        vec![
            make_library_change(ItemChanges {
                updated_ids: vec!["a".into()],
                ..ItemChanges::default()
            }),
            CollectionEvent::Synced
        ]
    );
    assert_eq!(list_titles(&fixture, "f"), ["A"]);
    assert_eq!(list_titles(&fixture, ROOT_FOLDER_ID), ["F"]);
}

#[tokio::test]
async fn a_failed_sync_keeps_the_stored_collection() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    fixture.server.state().add_playlist("a", "A", &[]);
    fixture.sync().await;
    fixture
        .server
        .fail_next("GET", "favorites/ids", Fault::DropBeforeApply);

    let error = fixture
        .collection
        .sync(SyncMode::Delta, SyncScope::All)
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Interrupted);
    assert_eq!(
        fixture.drain_events(),
        vec![CollectionEvent::SyncFailed(ErrorKind::Interrupted)]
    );
    assert_eq!(list_titles(&fixture, ROOT_FOLDER_ID), ["A"]);
}

#[tokio::test]
async fn a_full_sync_refreshes_what_the_ids_cannot_show() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("playlists", "p");
    fixture.server.state().add_playlist("p", "Old", &[]);
    fixture.sync().await;
    fixture
        .server
        .state()
        .edit_playlist("p", |playlist| playlist.title = "New".into());

    fixture
        .collection
        .sync(SyncMode::Full, SyncScope::Favorites)
        .await
        .unwrap();

    let favorites = fixture
        .collection
        .store()
        .favorites(FavoriteKind::Playlist)
        .unwrap();
    assert_eq!(favorites[0].item["title"], "New");
}

#[tokio::test]
async fn mixes_beyond_the_first_page_are_kept() {
    let mut fixture = Fixture::start().await;
    for index in 0..80 {
        fixture
            .server
            .state()
            .mixes
            .push((format!("m{index}"), index));
    }

    fixture.sync().await;
    fixture.sync().await;

    let store = fixture.collection.store();
    assert_eq!(store.favorite_ids(FavoriteKind::Mix).unwrap().len(), 80);
}

#[tokio::test]
async fn a_kind_missing_from_the_ids_is_read_from_its_list() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().unlisted_kind = Some("VIDEO".into());
    fixture.server.state().like("videos", 7);
    fixture.sync().await;
    fixture.server.state().like("videos", 8);

    fixture.sync().await;

    let store = fixture.collection.store();
    assert_eq!(store.favorite_ids(FavoriteKind::Video).unwrap().len(), 2);
}

#[tokio::test]
async fn another_account_does_not_receive_the_running_sync() {
    let fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    let held_reply = fixture.server.hold_next("GET", "favorites/tracks");
    let sync = tokio::spawn({
        let collection = fixture.collection.clone();
        async move { collection.sync(SyncMode::Delta, SyncScope::All).await }
    });
    fixture
        .server
        .wait_for_request("GET", "favorites/tracks")
        .await;
    let mut tokens = fixture.collection.client.tokens().unwrap();
    tokens.user_id = Some(2);
    fixture.collection.client.set_tokens(Some(tokens));
    held_reply.release();

    let error = sync.await.unwrap().unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Internal);
    let store = fixture.collection.store();
    assert!(store.favorites(FavoriteKind::Track).unwrap().is_empty());
}
