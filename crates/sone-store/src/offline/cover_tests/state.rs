use serde_json::json;

use super::{
    enable, first_due, list_wanted, make_key, make_track, make_track_keys, make_track_wanted,
    open_store, reconcile, store_track_cover, NOW_SECS,
};
use crate::offline::OfflineCollection;
use serde_json::Value;

#[test]
fn a_cover_without_a_file_is_retried_after_its_delay() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    enable(&store, &playlist, json!({}), &[make_track(1, "a-b")]);
    reconcile(&store);
    let key = make_key("a-b", 160);

    assert_eq!(first_due(&store, NOW_SECS), Some(key.clone()));
    for failed_key in make_track_keys("a-b") {
        let attempts = store
            .fail_offline_cover(&failed_key, "down", NOW_SECS + 30)
            .unwrap();
        assert_eq!(attempts, 1);
    }

    assert_eq!(first_due(&store, NOW_SECS + 29), None);
    assert_eq!(
        store.next_offline_cover_retry_at_secs().unwrap(),
        Some(NOW_SECS + 30)
    );
    assert_eq!(first_due(&store, NOW_SECS + 30), Some(key.clone()));
    assert_eq!(store.offline_cover_attempts(&key).unwrap(), 1);
}

#[test]
fn a_cover_whose_row_is_gone_is_not_marked_as_stored() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    enable(&store, &playlist, json!({}), &[make_track(1, "a-b")]);
    reconcile(&store);
    store.disable_offline(&playlist).unwrap();
    reconcile(&store);

    assert!(!store
        .finish_offline_cover(&make_key("a-b", 160), "file")
        .unwrap());
}

#[test]
fn tracks_and_collections_without_their_cover_are_listed_with_the_last_error() {
    let store = open_store();
    let album = OfflineCollection::Album(7);
    enable(
        &store,
        &album,
        json!({ "cover": "al-cv" }),
        &[make_track(1, "al-cv")],
    );
    reconcile(&store);
    let key = make_key("al-cv", 160);
    store.fail_offline_cover(&key, "down", 0).unwrap();

    let gaps = store.offline_cover_gaps().unwrap();
    assert_eq!(gaps.track_errors.get(&1), Some(&Some("down".to_string())));
    assert!(gaps.collections.contains(&album));

    for size in [160, 640, 1280] {
        let key = make_key("al-cv", size);
        store.finish_offline_cover(&key, "f").unwrap();
    }
    assert_eq!(store.offline_cover_gaps().unwrap(), Default::default());
}

#[test]
fn a_cover_file_that_is_gone_is_wanted_again() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    enable(&store, &playlist, json!({}), &[make_track(1, "a-b")]);
    reconcile(&store);
    let key = make_key("a-b", 160);
    let file_ids = store_track_cover(&store, "a-b");
    assert_eq!(first_due(&store, NOW_SECS), None);

    assert!(store
        .discard_offline_cover_file(&key, &file_ids[0])
        .unwrap());

    assert_eq!(first_due(&store, NOW_SECS), Some(key));
}

#[test]
fn a_cover_the_server_does_not_have_stops_holding_back_its_download() {
    let store = open_store();
    let album = OfflineCollection::Album(7);
    enable(
        &store,
        &album,
        json!({ "cover": "al-cv" }),
        &[make_track(1, "al-cv")],
    );
    reconcile(&store);
    for size in [160, 640, 1280] {
        let key = make_key("al-cv", size);
        store
            .mark_offline_cover_absent(&key, "404", NOW_SECS + 100)
            .unwrap();
    }

    assert_eq!(store.offline_cover_gaps().unwrap(), Default::default());
    assert_eq!(first_due(&store, NOW_SECS + 99), None);
    assert_eq!(
        first_due(&store, NOW_SECS + 100),
        Some(make_key("al-cv", 160))
    );
}

#[test]
fn a_cover_id_that_is_no_plain_id_is_never_requested() {
    let store = open_store();
    let tracks = ["a/../b", "a-b?x", "a b", "https://x/y.jpg", "", "ok-1"];
    let items: Vec<Value> = tracks
        .iter()
        .zip(1..)
        .map(|(cover, id)| make_track(id, cover))
        .collect();
    enable(
        &store,
        &OfflineCollection::Playlist("p".into()),
        json!({}),
        &items,
    );

    reconcile(&store);

    assert_eq!(list_wanted(&store), make_track_wanted("ok-1"));
}

#[test]
fn due_covers_come_in_order_up_to_the_limit() {
    let store = open_store();
    let tracks = [
        make_track(1, "c-c"),
        make_track(2, "a-a"),
        make_track(3, "b-b"),
    ];
    enable(
        &store,
        &OfflineCollection::Playlist("p".into()),
        json!({}),
        &tracks,
    );
    reconcile(&store);

    let due = store.list_due_covers(NOW_SECS, 4).unwrap();

    let mut expected = make_track_keys("a-a");
    expected.push(make_key("b-b", 160));
    assert_eq!(due, expected);
}

#[test]
fn a_missing_size_is_served_by_the_nearest_larger_stored_size_and_then_the_nearest_smaller() {
    let store = open_store();
    let album = OfflineCollection::Album(7);
    enable(&store, &album, json!({ "cover": "al-cv" }), &[]);
    reconcile(&store);
    let nearest = |size| {
        let stored = store.nearest_offline_cover_file(&make_key("al-cv", size));
        stored.unwrap().map(|(key, file_id)| (key.size, file_id))
    };
    assert_eq!(nearest(160), None);

    store
        .finish_offline_cover(&make_key("al-cv", 160), "small")
        .unwrap();
    assert_eq!(nearest(1280), Some((160, "small".into())));
    assert_eq!(nearest(160), Some((160, "small".into())));

    store
        .finish_offline_cover(&make_key("al-cv", 1280), "large")
        .unwrap();
    assert_eq!(nearest(320), Some((1280, "large".into())));
    assert_eq!(nearest(80), Some((160, "small".into())));

    store
        .finish_offline_cover(&make_key("al-cv", 640), "medium")
        .unwrap();
    assert_eq!(nearest(320), Some((640, "medium".into())));
    assert_eq!(nearest(640), Some((640, "medium".into())));
    assert_eq!(
        store
            .nearest_offline_cover_file(&make_key("other", 640))
            .unwrap(),
        None
    );
}
