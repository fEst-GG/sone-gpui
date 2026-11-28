use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::{App, Global};
use sone_core::now_secs;
use sone_services::lyrics::LyricsChain;
use sone_store::LibraryStore;
use tidal_client::tidal_api::TidalTrack;

use super::request::{make_query, uses_extras};
use super::stored::make_stored;
use crate::backend::AppState;

const REQUEST_GAP: Duration = Duration::from_millis(300);

#[derive(Default)]
struct OfflineLyricsSync {
    is_running: bool,
    attempted_ids: Arc<Mutex<HashSet<u64>>>,
}

impl Global for OfflineLyricsSync {}

pub fn sync_offline_lyrics(cx: &mut App) {
    let sync = cx.default_global::<OfflineLyricsSync>();
    if sync.is_running {
        return;
    }
    sync.is_running = true;
    let attempted_ids = sync.attempted_ids.clone();
    let state = AppState::global(cx);
    let store = state.collection.store().clone();
    let chain = state.lyrics.clone();
    let uses_extras = uses_extras(cx);
    let request = state.spawn(async move {
        store_missing_lyrics(&store, &chain, uses_extras, &attempted_ids, REQUEST_GAP).await
    });
    cx.spawn(async move |cx| {
        let _ = request.await;
        cx.update(|cx| cx.default_global::<OfflineLyricsSync>().is_running = false);
    })
    .detach();
}

pub(super) async fn store_missing_lyrics(
    store: &LibraryStore,
    chain: &LyricsChain,
    uses_extras: bool,
    attempted_ids: &Mutex<HashSet<u64>>,
    gap: Duration,
) -> usize {
    let mut stored_count = 0;
    loop {
        let Ok(missing_ids) = store.offline_tracks_without_lyrics() else {
            return stored_count;
        };
        let next = {
            let mut attempted = attempted_ids.lock().unwrap_or_else(|e| e.into_inner());
            missing_ids.into_iter().find(|id| attempted.insert(*id))
        };
        let Some(track_id) = next else {
            return stored_count;
        };
        let track = store
            .offline_track_item(track_id)
            .ok()
            .flatten()
            .and_then(|item| serde_json::from_value::<TidalTrack>(item).ok());
        let Some(track) = track else {
            continue;
        };
        let Ok(lyrics) = chain.fetch(&make_query(&track), uses_extras).await else {
            continue;
        };
        if store
            .save_offline_lyrics(track_id, &make_stored(&lyrics), now_secs())
            .unwrap_or(false)
        {
            stored_count += 1;
        }
        tokio::time::sleep(gap).await;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use serde_json::json;
    use sone_services::async_trait;
    use sone_services::lyrics::{Lyrics, LyricsChain, LyricsError, LyricsProvider, TrackQuery};
    use sone_store::{
        LibraryStore, ListedTrack, OfflineCollection, OfflineMedia, PartialFile, TrackList,
    };

    use super::store_missing_lyrics;
    use crate::lyrics::test_support::FakePlainProvider;

    struct FakeCountingProvider {
        answer: Result<Option<Lyrics>, LyricsError>,
        calls: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl LyricsProvider for FakeCountingProvider {
        fn name(&self) -> &str {
            "counting"
        }

        async fn fetch(&self, _: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.answer.clone()
        }
    }

    fn make_chain(answer: Result<Option<Lyrics>, LyricsError>) -> (LyricsChain, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let provider = FakeCountingProvider {
            answer,
            calls: calls.clone(),
        };
        (LyricsChain::new(Arc::new(provider), Vec::new()), calls)
    }

    fn make_store_with_ready_track(track_id: u64) -> LibraryStore {
        let store = LibraryStore::open_in_memory().unwrap();
        let collection = OfflineCollection::Album(7);
        store.enable_offline(&collection, 1).unwrap();
        let item = json!({ "id": track_id, "title": "Song", "duration": 100,
            "artist": { "id": 1, "name": "Artist" } });
        let list = TrackList {
            header: json!({}),
            tracks: vec![ListedTrack {
                position: 0,
                track_id,
                is_video: false,
                item,
            }],
            revision: None,
        };
        store.replace_track_list(&collection, &list, 1).unwrap();
        store.reconcile_offline_tracks(true, 1).unwrap();
        store.claim_offline_track(1).unwrap();
        let file = PartialFile {
            file_id: "f".into(),
            fingerprint: "FLAC".into(),
            segment_sizes: Vec::new(),
        };
        store.save_partial_file(track_id, &file).unwrap();
        store
            .finish_offline_track(track_id, "f", &OfflineMedia::default(), 1)
            .unwrap();
        store
    }

    async fn store_missing(
        store: &LibraryStore,
        chain: &LyricsChain,
        attempted: &Mutex<HashSet<u64>>,
    ) -> usize {
        store_missing_lyrics(store, chain, true, attempted, Duration::ZERO).await
    }

    #[tokio::test]
    async fn a_downloaded_track_gets_the_lyrics_of_the_chain_stored_with_it() {
        let store = make_store_with_ready_track(5);
        let chain = LyricsChain::new(Arc::new(FakePlainProvider), Vec::new());

        let count = store_missing(&store, &chain, &Mutex::default()).await;

        assert_eq!(count, 1);
        let stored = store.offline_lyrics(5).unwrap().unwrap();
        assert_eq!(stored.text.as_deref(), Some("words"));
        assert!(store.offline_tracks_without_lyrics().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_track_without_lyrics_is_stored_as_empty_and_asked_for_once() {
        let store = make_store_with_ready_track(5);
        let (chain, calls) = make_chain(Ok(None));
        let attempted = Mutex::default();

        store_missing(&store, &chain, &attempted).await;
        store_missing(&store, &chain, &attempted).await;

        assert!(store.offline_lyrics(5).unwrap().unwrap().is_empty());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_failed_request_stores_nothing_and_is_not_repeated_in_the_same_session() {
        let store = make_store_with_ready_track(5);
        let (chain, calls) = make_chain(Err(LyricsError("offline".into())));
        let attempted = Mutex::default();

        assert_eq!(store_missing(&store, &chain, &attempted).await, 0);
        assert_eq!(store_missing(&store, &chain, &attempted).await, 0);

        assert_eq!(store.offline_lyrics(5).unwrap(), None);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(store_missing(&store, &chain, &Mutex::default()).await, 0);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
