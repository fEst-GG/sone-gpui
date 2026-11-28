use super::tests::{enable, open_store, reconcile, set_account, NOW_SECS};
use super::{OfflineCollection, OfflineMedia, StoredLyrics};
use crate::LibraryStore;

fn make_lyrics() -> StoredLyrics {
    StoredLyrics {
        provider: Some("LRCLIB".into()),
        text: Some("one".into()),
        synced_text: Some("[00:01.000] one".into()),
        is_right_to_left: true,
        source_bit: 2,
        asked_mask: 3,
    }
}

fn make_ready_track(store: &LibraryStore, track_id: u64) {
    enable(store, &OfflineCollection::Album(7), &[track_id]);
    reconcile(store);
    store.claim_offline_track(NOW_SECS).unwrap();
    let partial_file = super::PartialFile {
        file_id: "f".into(),
        fingerprint: "FLAC".into(),
        segment_sizes: Vec::new(),
    };
    store.save_partial_file(track_id, &partial_file).unwrap();
    store
        .finish_offline_track(track_id, "f", &OfflineMedia::default(), NOW_SECS)
        .unwrap();
}

#[test]
fn lyrics_are_stored_for_a_downloaded_track_and_read_back() {
    let store = open_store();
    make_ready_track(&store, 5);

    assert_eq!(store.offline_lyrics(5).unwrap(), None);
    assert!(store
        .save_offline_lyrics(5, &make_lyrics(), NOW_SECS)
        .unwrap());
    assert_eq!(store.offline_lyrics(5).unwrap(), Some(make_lyrics()));

    let replacement = StoredLyrics {
        text: Some("two".into()),
        ..StoredLyrics::default()
    };
    store
        .save_offline_lyrics(5, &replacement, NOW_SECS)
        .unwrap();
    assert_eq!(store.offline_lyrics(5).unwrap(), Some(replacement));
}

#[test]
fn lyrics_of_a_track_that_is_not_offline_are_not_stored() {
    let store = open_store();
    assert!(!store
        .save_offline_lyrics(9, &make_lyrics(), NOW_SECS)
        .unwrap());
    assert_eq!(store.offline_lyrics(9).unwrap(), None);
}

#[test]
fn only_ready_tracks_without_a_stored_answer_are_listed_and_an_empty_answer_counts() {
    let store = open_store();
    make_ready_track(&store, 5);
    enable(&store, &OfflineCollection::Album(8), &[6]);
    reconcile(&store);
    assert_eq!(store.offline_tracks_without_lyrics(1).unwrap(), [5]);

    let empty = StoredLyrics {
        asked_mask: 3,
        ..StoredLyrics::default()
    };
    store.save_offline_lyrics(5, &empty, NOW_SECS).unwrap();
    assert!(store.offline_tracks_without_lyrics(1).unwrap().is_empty());
    assert!(StoredLyrics::default().is_empty());
    assert!(!make_lyrics().is_empty());
}

#[test]
fn an_empty_answer_blocks_a_new_lookup_only_when_it_asked_every_enabled_source() {
    let store = open_store();
    make_ready_track(&store, 5);
    let empty = StoredLyrics {
        asked_mask: 1,
        ..StoredLyrics::default()
    };
    store.save_offline_lyrics(5, &empty, NOW_SECS).unwrap();

    assert!(store.offline_tracks_without_lyrics(1).unwrap().is_empty());
    assert_eq!(store.offline_tracks_without_lyrics(3).unwrap(), [5]);
    assert_eq!(store.offline_tracks_without_lyrics(7).unwrap(), [5]);
}

#[test]
fn stored_lyrics_are_usable_only_while_their_source_is_enabled() {
    let lyrics = make_lyrics();
    assert!(lyrics.is_usable_with(3));
    assert!(lyrics.is_usable_with(2));
    assert!(!lyrics.is_usable_with(1));
    assert!(!StoredLyrics::default().is_usable_with(7));
}

#[test]
fn removing_the_download_removes_its_lyrics() {
    let store = open_store();
    make_ready_track(&store, 5);
    store
        .save_offline_lyrics(5, &make_lyrics(), NOW_SECS)
        .unwrap();

    store.disable_offline(&OfflineCollection::Album(7)).unwrap();
    reconcile(&store);

    assert!(store.offline_tracks().unwrap().is_empty());
    assert_eq!(store.offline_lyrics(5).unwrap(), None);
}

#[test]
fn another_account_starts_without_stored_lyrics() {
    let store = open_store();
    make_ready_track(&store, 5);
    store
        .save_offline_lyrics(5, &make_lyrics(), NOW_SECS)
        .unwrap();

    set_account(&store, 2);

    assert_eq!(store.offline_lyrics(5).unwrap(), None);
}

#[test]
fn the_stored_item_of_a_track_comes_from_its_collection_or_the_favorites() {
    let store = open_store();
    enable(&store, &OfflineCollection::Album(7), &[5]);
    assert_eq!(
        store.offline_track_item(5).unwrap(),
        Some(serde_json::json!({ "id": 5 }))
    );
    assert_eq!(store.offline_track_item(6).unwrap(), None);
}

#[test]
fn stored_lyrics_of_a_disabled_source_are_listed_for_a_new_lookup() {
    let store = open_store();
    make_ready_track(&store, 5);
    store
        .save_offline_lyrics(5, &make_lyrics(), NOW_SECS)
        .unwrap();

    assert_eq!(store.offline_tracks_without_lyrics(1).unwrap(), [5]);
    assert_eq!(store.offline_tracks_without_lyrics(4).unwrap(), [5]);
    assert!(store.offline_tracks_without_lyrics(3).unwrap().is_empty());
    assert!(store.offline_tracks_without_lyrics(2).unwrap().is_empty());
}
