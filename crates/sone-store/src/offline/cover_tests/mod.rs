mod ownership;
mod reconcile;
mod state;

use serde_json::{json, Value};

use super::{CoverKey, ListedTrack, OfflineCollection, TrackList, TRACK_COVER_SIZES};
use crate::{Account, LibraryStore};

pub(super) const NOW_SECS: u64 = 1000;

pub(super) fn open_store() -> LibraryStore {
    let store = LibraryStore::open_in_memory().unwrap();
    let account = Account {
        user_id: 1,
        country_code: "DE".into(),
    };
    store.set_account(&account).unwrap();
    store
}

pub(super) fn make_key(cover_id: &str, size: u32) -> CoverKey {
    CoverKey {
        cover_id: cover_id.into(),
        size,
    }
}

pub(super) fn make_track(id: u64, cover: &str) -> Value {
    json!({ "id": id, "album": { "id": 1, "cover": cover } })
}

pub(super) fn enable(
    store: &LibraryStore,
    collection: &OfflineCollection,
    header: Value,
    tracks: &[Value],
) {
    store.enable_offline(collection, NOW_SECS).unwrap();
    let list = TrackList {
        header,
        tracks: tracks
            .iter()
            .zip(0..)
            .map(|(item, position)| ListedTrack {
                position,
                track_id: item["id"].as_u64().unwrap(),
                is_video: false,
                item: item.clone(),
            })
            .collect(),
        revision: None,
    };
    store
        .replace_track_list(collection, &list, NOW_SECS)
        .unwrap();
}

pub(super) fn reconcile(store: &LibraryStore) -> super::OfflineCoverChanges {
    store.reconcile_offline_tracks(true, NOW_SECS).unwrap();
    store.reconcile_offline_covers().unwrap()
}

pub(super) fn first_due(store: &LibraryStore, now_secs: u64) -> Option<CoverKey> {
    store.list_due_covers(now_secs, 1).unwrap().pop()
}

pub(super) fn list_wanted(store: &LibraryStore) -> Vec<(String, u32)> {
    let mut wanted = Vec::new();
    while let Some(key) = first_due(store, i64::MAX as u64) {
        store.finish_offline_cover(&key, "file").unwrap();
        wanted.push((key.cover_id, key.size));
    }
    wanted.sort();
    wanted
}

pub(super) fn make_track_keys(cover_id: &str) -> Vec<CoverKey> {
    TRACK_COVER_SIZES
        .iter()
        .map(|size| make_key(cover_id, *size))
        .collect()
}

pub(super) fn make_track_wanted(cover_id: &str) -> Vec<(String, u32)> {
    TRACK_COVER_SIZES
        .iter()
        .map(|size| (cover_id.to_string(), *size))
        .collect()
}

pub(super) fn store_track_cover(store: &LibraryStore, cover_id: &str) -> Vec<String> {
    make_track_keys(cover_id)
        .iter()
        .map(|key| {
            let file_id = format!("file-{cover_id}-{}", key.size);
            assert!(store.finish_offline_cover(key, &file_id).unwrap());
            file_id
        })
        .collect()
}
