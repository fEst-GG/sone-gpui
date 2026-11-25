use serde_json::json;
use tidal_client::tidal_api::FavoriteKind;

use super::{
    enable, list_wanted, make_key, make_track, make_track_wanted, open_store, reconcile, NOW_SECS,
};
use crate::offline::{OfflineCollection, ALBUM_COVER_SIZES, PLAYLIST_COVER_SIZES};
use crate::Favorite;

#[test]
fn tracks_of_one_album_want_one_cover_between_them() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    let tracks = [
        make_track(1, "a-b"),
        make_track(2, "a-b"),
        make_track(3, "c-d"),
    ];
    enable(&store, &playlist, json!({ "title": "Road" }), &tracks);

    let changes = reconcile(&store);

    assert_eq!(changes.added_count, 6);
    let mut expected = make_track_wanted("a-b");
    expected.extend(make_track_wanted("c-d"));
    assert_eq!(list_wanted(&store), expected);
    assert!(reconcile(&store).is_empty());
}

#[test]
fn a_loved_track_wants_the_cover_of_its_album() {
    let store = open_store();
    let favorite = Favorite {
        id: "5".into(),
        added_at: "2026".into(),
        item: make_track(5, "e-f"),
    };
    store
        .upsert_favorites(FavoriteKind::Track, &[favorite])
        .unwrap();
    store
        .enable_offline(&OfflineCollection::LovedTracks, NOW_SECS)
        .unwrap();

    reconcile(&store);

    assert_eq!(list_wanted(&store), make_track_wanted("e-f"));
}

#[test]
fn a_playlist_and_an_album_want_their_own_cover_in_every_size_the_pages_show() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    let album = OfflineCollection::Album(7);
    enable(&store, &playlist, json!({ "squareImage": "p-img" }), &[]);
    enable(&store, &album, json!({ "cover": "al-cv" }), &[]);

    reconcile(&store);

    let wanted = list_wanted(&store);
    let expected = |cover: &str, sizes: &[u32]| -> Vec<(String, u32)> {
        sizes
            .iter()
            .map(|size| (cover.to_string(), *size))
            .collect()
    };
    let mut expected_all = expected("al-cv", &ALBUM_COVER_SIZES);
    expected_all.extend(expected("p-img", &PLAYLIST_COVER_SIZES));
    expected_all.sort();
    assert_eq!(wanted, expected_all);
}

#[test]
fn the_last_track_to_use_a_cover_takes_its_file_along() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    enable(
        &store,
        &playlist,
        json!({}),
        &[
            make_track(1, "a-b"),
            make_track(2, "a-b"),
            make_track(3, "c-d"),
        ],
    );
    reconcile(&store);
    for key in [make_key("a-b", 160), make_key("c-d", 160)] {
        let file_id = format!("file-{}", key.cover_id);
        assert!(store.finish_offline_cover(&key, &file_id).unwrap());
    }

    enable(
        &store,
        &playlist,
        json!({}),
        &[make_track(2, "a-b"), make_track(3, "c-d")],
    );
    assert!(reconcile(&store).removed_file_ids.is_empty());

    enable(&store, &playlist, json!({}), &[make_track(3, "c-d")]);
    assert_eq!(reconcile(&store).removed_file_ids, ["file-a-b"]);
    assert_eq!(
        store.offline_cover_file(&make_key("c-d", 160)).unwrap(),
        Some("file-c-d".into())
    );
    assert_eq!(
        store.offline_cover_file(&make_key("a-b", 160)).unwrap(),
        None
    );
}

#[test]
fn a_cover_shared_by_a_track_and_a_collection_stays_until_both_are_gone() {
    let store = open_store();
    let album = OfflineCollection::Album(7);
    enable(
        &store,
        &album,
        json!({ "cover": "a-b" }),
        &[make_track(1, "a-b")],
    );
    reconcile(&store);
    assert!(store
        .finish_offline_cover(&make_key("a-b", 160), "small")
        .unwrap());
    assert!(store
        .finish_offline_cover(&make_key("a-b", 640), "large")
        .unwrap());

    enable(&store, &album, json!({ "cover": "a-b" }), &[]);
    assert!(reconcile(&store).removed_file_ids.is_empty());

    store.disable_offline(&album).unwrap();
    let mut removed = reconcile(&store).removed_file_ids;
    removed.sort();
    assert_eq!(removed, ["large", "small"]);
}
