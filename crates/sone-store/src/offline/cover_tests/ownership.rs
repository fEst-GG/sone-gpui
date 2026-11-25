use rusqlite::Connection;
use serde_json::json;
use tidal_client::tidal_api::FavoriteKind;

use super::{enable, make_key, make_track, open_store, reconcile, NOW_SECS};
use crate::offline::OfflineCollection;
use crate::schema::migrate_to;
use crate::{Account, Favorite, LibraryStore};

fn like(store: &LibraryStore, track_id: u64, cover: &str) {
    let favorite = Favorite {
        id: track_id.to_string(),
        added_at: "2026".into(),
        item: make_track(track_id, cover),
    };
    store
        .upsert_favorites(FavoriteKind::Track, &[favorite])
        .unwrap();
}

fn store_cover(store: &LibraryStore, cover: &str) {
    let key = make_key(cover, 160);
    assert!(store
        .finish_offline_cover(&key, &format!("file-{cover}"))
        .unwrap());
}

fn download_loved_track(store: &LibraryStore, track_id: u64, cover: &str) {
    like(store, track_id, cover);
    store
        .enable_offline(&OfflineCollection::LovedTracks, NOW_SECS)
        .unwrap();
    reconcile(store);
    store_cover(store, cover);
}

#[test]
fn a_cleared_library_leaves_the_cover_of_a_downloaded_loved_track() {
    let store = open_store();
    download_loved_track(&store, 5, "e-f");

    store.clear_library().unwrap();
    store.reconcile_offline_tracks(false, NOW_SECS).unwrap();
    let changes = store.reconcile_offline_covers().unwrap();

    assert!(changes.is_empty());
    assert_eq!(
        store.offline_cover_file(&make_key("e-f", 160)).unwrap(),
        Some("file-e-f".into())
    );
    assert_eq!(store.offline_cover_gaps().unwrap(), Default::default());
}

#[test]
fn the_same_user_signing_in_after_a_rejected_session_keeps_the_cover() {
    let store = open_store();
    download_loved_track(&store, 5, "e-f");
    store.clear_library().unwrap();
    store.reconcile_offline_tracks(false, NOW_SECS).unwrap();
    store.reconcile_offline_covers().unwrap();

    let account = Account {
        user_id: 1,
        country_code: "DE".into(),
    };
    store.set_account(&account).unwrap();
    like(&store, 5, "e-f");
    let changes = reconcile(&store);

    assert!(changes.is_empty());
    assert_eq!(
        store.offline_cover_file(&make_key("e-f", 160)).unwrap(),
        Some("file-e-f".into())
    );
}

#[test]
fn an_unliked_track_takes_its_cover_along_once_the_removal_is_confirmed() {
    let store = open_store();
    download_loved_track(&store, 5, "e-f");
    store
        .remove_favorites(FavoriteKind::Track, &["5".into()])
        .unwrap();

    let changes = reconcile(&store);

    assert_eq!(changes.removed_file_ids, ["file-e-f"]);
    assert!(store.offline_track(5).unwrap().is_none());
}

#[test]
fn a_cover_of_a_loved_track_and_an_album_stays_until_both_rows_are_gone() {
    let store = open_store();
    let album = OfflineCollection::Album(7);
    enable(&store, &album, json!({ "cover": "a-b" }), &[]);
    download_loved_track(&store, 1, "a-b");
    store.clear_library().unwrap();
    store.reconcile_offline_tracks(false, NOW_SECS).unwrap();
    assert!(store.reconcile_offline_covers().unwrap().is_empty());

    store.disable_offline(&album).unwrap();
    assert!(reconcile_unconfirmed(&store).removed_file_ids.is_empty());

    store.reconcile_offline_tracks(true, NOW_SECS).unwrap();
    let changes = store.reconcile_offline_covers().unwrap();
    assert_eq!(changes.removed_file_ids, ["file-a-b"]);
}

fn reconcile_unconfirmed(store: &LibraryStore) -> crate::offline::OfflineCoverChanges {
    store.reconcile_offline_tracks(false, NOW_SECS).unwrap();
    store.reconcile_offline_covers().unwrap()
}

#[test]
fn a_new_cover_of_a_track_is_fetched_before_the_old_one_goes() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    enable(&store, &playlist, json!({}), &[make_track(1, "a-b")]);
    reconcile(&store);
    store_cover(&store, "a-b");

    enable(&store, &playlist, json!({}), &[make_track(1, "c-d")]);
    let changes = reconcile(&store);

    assert_eq!(changes.added_count, 1);
    assert!(changes.removed_file_ids.is_empty());
    assert_eq!(
        store.offline_cover_file(&make_key("a-b", 160)).unwrap(),
        Some("file-a-b".into())
    );
    assert_eq!(store.offline_cover_gaps().unwrap(), Default::default());

    store_cover(&store, "c-d");
    let changes = reconcile(&store);
    assert_eq!(changes.removed_file_ids, ["file-a-b"]);
    assert!(reconcile(&store).is_empty());
}

#[test]
fn a_new_cover_of_a_collection_is_fetched_before_the_old_one_goes() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    enable(&store, &playlist, json!({ "squareImage": "a-b" }), &[]);
    reconcile(&store);
    for size in [160, 640] {
        let key = make_key("a-b", size);
        assert!(store
            .finish_offline_cover(&key, &format!("old-{size}"))
            .unwrap());
    }

    enable(&store, &playlist, json!({ "squareImage": "c-d" }), &[]);
    assert!(reconcile(&store).removed_file_ids.is_empty());
    assert_eq!(store.offline_cover_gaps().unwrap(), Default::default());

    for size in [160, 640] {
        let key = make_key("c-d", size);
        assert!(store
            .finish_offline_cover(&key, &format!("new-{size}"))
            .unwrap());
    }
    let mut removed = reconcile(&store).removed_file_ids;
    removed.sort();
    assert_eq!(removed, ["old-160", "old-640"]);
}

#[test]
fn a_new_cover_the_server_lacks_in_some_sizes_replaces_the_old_one() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    enable(&store, &playlist, json!({ "squareImage": "a-b" }), &[]);
    reconcile(&store);
    for size in [160, 640] {
        let key = make_key("a-b", size);
        assert!(store
            .finish_offline_cover(&key, &format!("old-{size}"))
            .unwrap());
    }
    enable(&store, &playlist, json!({ "squareImage": "c-d" }), &[]);
    reconcile(&store);
    let key = make_key("c-d", 160);
    assert!(store.finish_offline_cover(&key, "new-160").unwrap());
    store
        .mark_offline_cover_absent(&make_key("c-d", 640), "404", NOW_SECS)
        .unwrap();

    let changes = reconcile(&store);

    assert_eq!(changes.adopted_count, 1);
    let mut removed = changes.removed_file_ids;
    removed.sort();
    assert_eq!(removed, ["old-160", "old-640"]);
}

#[test]
fn a_new_cover_the_server_lacks_altogether_leaves_the_old_one() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    enable(&store, &playlist, json!({ "squareImage": "a-b" }), &[]);
    reconcile(&store);
    for size in [160, 640] {
        let key = make_key("a-b", size);
        assert!(store
            .finish_offline_cover(&key, &format!("old-{size}"))
            .unwrap());
    }
    enable(&store, &playlist, json!({ "squareImage": "c-d" }), &[]);
    reconcile(&store);
    for size in [160, 640] {
        let key = make_key("c-d", size);
        store
            .mark_offline_cover_absent(&key, "404", NOW_SECS)
            .unwrap();
    }

    let changes = reconcile(&store);

    assert!(changes.is_empty());
    assert_eq!(
        store.offline_cover_file(&make_key("a-b", 160)).unwrap(),
        Some("old-160".into())
    );
}

#[test]
fn a_track_in_two_places_keeps_the_cover_it_has() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    enable(&store, &playlist, json!({}), &[make_track(1, "c-d")]);
    reconcile(&store);
    store_cover(&store, "c-d");

    like(&store, 1, "a-b");
    store
        .enable_offline(&OfflineCollection::LovedTracks, NOW_SECS)
        .unwrap();
    let changes = reconcile(&store);

    assert!(changes.is_empty());
}

#[test]
fn a_database_from_before_the_cover_ids_keeps_the_covers_of_its_downloads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("library.sqlite");
    let mut connection = Connection::open(&path).unwrap();
    migrate_to(&mut connection, 5).unwrap();
    connection
        .execute_batch(
            "INSERT INTO account VALUES (1, 7, 'DE', 55);
             INSERT INTO favorites VALUES ('tracks', '5', '2026', '{\"id\":5,\"album\":{\"cover\":\"e-f\"}}');
             INSERT INTO offline_collections (kind, id, enabled_at_secs, header, synced_at_secs)
                VALUES ('loved_tracks', '', 10, NULL, 0),
                       ('playlist', 'p', 10, '{\"squareImage\":\"p-img\"}', 20);
             INSERT INTO offline_tracks (track_id, queue_position, is_loved, state, file_id,
                queued_at_secs) VALUES (5, 1, 1, 'ready', 'abc', 11);
             INSERT INTO offline_covers (cover_id, size, file_id) VALUES
                ('e-f', 160, 'cover-e-f'), ('p-img', 160, 'cover-p'), ('p-img', 640, 'cover-p6');",
        )
        .unwrap();
    drop(connection);
    let store = LibraryStore::open(&path).unwrap();
    assert!(store.reconcile_offline_covers().unwrap().is_empty());

    store.clear_library().unwrap();
    store.reconcile_offline_tracks(false, NOW_SECS).unwrap();
    let changes = store.reconcile_offline_covers().unwrap();

    assert!(changes.is_empty());
    assert_eq!(store.offline_cover_gaps().unwrap(), Default::default());
}
