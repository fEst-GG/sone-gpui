use serde_json::json;
use tidal_client::tidal_api::FavoriteKind;

use super::{
    ListedTrack, OfflineCollection, OfflineMedia, OfflinePlay, OfflineState, OfflineTrackChanges,
    PartialFile, RemovedTrack, TrackList,
};
use crate::{Account, Favorite, LibraryStore};

pub(super) const NOW_SECS: u64 = 1000;

pub(super) fn open_store() -> LibraryStore {
    let store = LibraryStore::open_in_memory().unwrap();
    set_account(&store, 1);
    store
}

pub(super) fn set_account(store: &LibraryStore, user_id: u64) {
    let account = Account {
        user_id,
        country_code: "DE".into(),
    };
    store.set_account(&account).unwrap();
}

fn love(store: &LibraryStore, ids: &[u64]) {
    let favorites: Vec<Favorite> = ids
        .iter()
        .map(|id| Favorite {
            id: id.to_string(),
            added_at: format!("2026-{:04}", 9999 - id),
            item: json!({ "id": id }),
        })
        .collect();
    store
        .upsert_favorites(FavoriteKind::Track, &favorites)
        .unwrap();
}

fn make_list(ids: &[u64]) -> TrackList {
    let tracks = ids.iter().zip(0..).map(|(id, position)| ListedTrack {
        position,
        track_id: *id,
        is_video: false,
        item: json!({ "id": id }),
    });
    TrackList {
        header: json!({ "title": "Road" }),
        tracks: tracks.collect(),
        revision: Some("r1".into()),
    }
}

pub(super) fn enable(store: &LibraryStore, collection: &OfflineCollection, ids: &[u64]) {
    store.enable_offline(collection, NOW_SECS).unwrap();
    store
        .replace_track_list(collection, &make_list(ids), NOW_SECS)
        .unwrap();
}

pub(super) fn reconcile(store: &LibraryStore) -> OfflineTrackChanges {
    store.reconcile_offline_tracks(true, NOW_SECS).unwrap()
}

fn make_removed(ids: &[u64]) -> Vec<RemovedTrack> {
    let tracks = ids.iter().map(|track_id| RemovedTrack {
        track_id: *track_id,
        file_id: None,
    });
    tracks.collect()
}

fn list_ids(store: &LibraryStore) -> Vec<u64> {
    let tracks = store.offline_tracks().unwrap();
    tracks.iter().map(|track| track.track_id).collect()
}

#[test]
fn a_track_stays_while_any_enabled_collection_holds_it() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    love(&store, &[1, 2]);
    assert!(reconcile(&store).is_empty());

    store
        .enable_offline(&OfflineCollection::LovedTracks, NOW_SECS)
        .unwrap();
    enable(&store, &playlist, &[2, 3, 2]);
    assert_eq!(reconcile(&store).added_ids, [1, 2, 3]);
    assert!(reconcile(&store).is_empty());

    store
        .remove_favorites(FavoriteKind::Track, &["1".into(), "2".into()])
        .unwrap();
    assert_eq!(reconcile(&store).removed_tracks, make_removed(&[1]));

    store.disable_offline(&playlist).unwrap();
    assert_eq!(reconcile(&store).removed_tracks, make_removed(&[2, 3]));
    assert_eq!(store.track_list(&playlist).unwrap(), None);
}

#[test]
fn a_track_unloved_without_confirmation_is_kept() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    love(&store, &[1]);
    store
        .enable_offline(&OfflineCollection::LovedTracks, NOW_SECS)
        .unwrap();
    enable(&store, &playlist, &[3]);
    reconcile(&store);
    love(&store, &[2]);
    store
        .remove_favorites(FavoriteKind::Track, &["1".into()])
        .unwrap();
    store
        .replace_track_list(&playlist, &make_list(&[]), NOW_SECS)
        .unwrap();
    let reconcile_unconfirmed = || store.reconcile_offline_tracks(false, NOW_SECS).unwrap();

    let changes = reconcile_unconfirmed();
    assert_eq!(changes.added_ids, [2]);
    assert_eq!(changes.removed_tracks, make_removed(&[3]));
    assert!(reconcile_unconfirmed().is_empty());

    store
        .disable_offline(&OfflineCollection::LovedTracks)
        .unwrap();
    assert_eq!(
        reconcile_unconfirmed().removed_tracks,
        make_removed(&[1, 2])
    );
}

#[test]
fn a_list_read_after_its_collection_was_disabled_is_dropped() {
    let store = open_store();
    let album = OfflineCollection::Album(7);
    enable(&store, &album, &[1]);
    assert_eq!(store.track_list(&album).unwrap(), Some(make_list(&[1])));
    store.disable_offline(&album).unwrap();

    let is_stored = store
        .replace_track_list(&album, &make_list(&[1]), NOW_SECS)
        .unwrap();

    assert!(!is_stored);
    assert!(reconcile(&store).is_empty());
}

#[test]
fn videos_in_a_playlist_are_listed_but_not_downloaded() {
    let store = open_store();
    let playlist = OfflineCollection::Playlist("p".into());
    let mut list = make_list(&[1, 2]);
    list.tracks[0].is_video = true;
    store.enable_offline(&playlist, NOW_SECS).unwrap();
    store
        .replace_track_list(&playlist, &list, NOW_SECS)
        .unwrap();

    assert_eq!(reconcile(&store).added_ids, [2]);
    let stored_list = store.track_list(&playlist).unwrap().unwrap();
    assert_eq!(stored_list.tracks.len(), 2);
}

#[test]
fn tracks_are_claimed_in_order_and_failed_ones_after_their_delay() {
    let store = open_store();
    enable(&store, &OfflineCollection::Album(7), &[5, 4, 3]);
    reconcile(&store);
    let claim = |now_secs| {
        let track = store.claim_offline_track(now_secs).unwrap();
        track.map(|track| track.track_id)
    };
    assert_eq!(claim(NOW_SECS), Some(5));
    store
        .fail_offline_track(5, OfflineState::Failed, "timeout", NOW_SECS + 30)
        .unwrap();
    assert_eq!(claim(NOW_SECS), Some(4));
    assert_eq!(claim(NOW_SECS), Some(3));
    assert_eq!(claim(NOW_SECS + 29), None);
    assert_eq!(
        store.next_offline_retry_at_secs().unwrap(),
        Some(NOW_SECS + 30)
    );

    let track = store.claim_offline_track(NOW_SECS + 30).unwrap().unwrap();

    assert_eq!((track.track_id, track.attempts), (5, 1));
    assert_eq!(track.error.as_deref(), Some("timeout"));
}

#[test]
fn a_partial_file_survives_a_restart_and_a_finished_one_is_ready() {
    let store = open_store();
    enable(&store, &OfflineCollection::Album(7), &[5]);
    reconcile(&store);
    store.claim_offline_track(NOW_SECS).unwrap();
    let partial_file = PartialFile {
        file_id: "f".into(),
        fingerprint: "FLAC".into(),
        segment_sizes: vec![10, 20],
    };
    assert!(store.save_partial_file(5, &partial_file).unwrap());

    store.requeue_interrupted_tracks().unwrap();
    let track = store.claim_offline_track(NOW_SECS).unwrap().unwrap();
    assert_eq!(track.partial_file, Some(partial_file));

    let media = OfflineMedia {
        size_bytes: 30,
        quality: "LOSSLESS".into(),
        sample_rate: Some(44_100),
        ..OfflineMedia::default()
    };
    assert!(!store
        .finish_offline_track(5, "other", &media, NOW_SECS)
        .unwrap());
    assert!(store
        .finish_offline_track(5, "f", &media, NOW_SECS)
        .unwrap());
    let track = store.offline_track(5).unwrap().unwrap();
    assert_eq!(track.state, OfflineState::Ready);
    assert_eq!(track.media, media);
    assert_eq!(track.partial_file, None);

    assert!(store.discard_offline_file(5, "f").unwrap());
    let track = store.offline_track(5).unwrap().unwrap();
    assert_eq!((track.state, track.file_id), (OfflineState::Queued, None));
}

#[test]
fn another_account_starts_without_offline_data() {
    let store = open_store();
    enable(&store, &OfflineCollection::Album(7), &[5]);
    reconcile(&store);
    let play = OfflinePlay {
        session_id: "s".into(),
        track_id: 5,
        actual_track_id: None,
        source_type: Some("ALBUM".into()),
        source_id: Some("7".into()),
        quality: "LOSSLESS".into(),
        audio_mode: "STEREO".into(),
        presentation: "FULL".into(),
        duration_secs: 180,
        started_at_secs: 1,
    };
    store.begin_offline_play(&play).unwrap();
    store.record_verified_session(1, NOW_SECS).unwrap();
    assert_eq!(store.offline_play_count().unwrap(), 1);
    store
        .set_account(&Account {
            user_id: 1,
            country_code: "FR".into(),
        })
        .unwrap();
    assert_eq!(store.session_verified_at_secs().unwrap(), NOW_SECS);

    set_account(&store, 2);

    assert!(store.offline_collections().unwrap().is_empty());
    assert!(list_ids(&store).is_empty());
    assert_eq!(store.offline_play_count().unwrap(), 0);
    assert_eq!(store.session_verified_at_secs().unwrap(), 0);
    store.record_verified_session(1, NOW_SECS).unwrap();
    assert_eq!(store.session_verified_at_secs().unwrap(), 0);
}
