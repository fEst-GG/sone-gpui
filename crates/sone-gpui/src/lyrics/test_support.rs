use std::sync::Arc;

use gpui_kit::{App, BorrowAppContext};
use serde_json::json;
use sone_services::async_trait;
use sone_services::lyrics::{
    LrcLine, Lyrics, LyricsChain, LyricsError, LyricsProvider, ProviderGroup, TrackQuery,
};
use sone_store::{
    LibraryStore, ListedTrack, OfflineCollection, OfflineMedia, PartialFile, TrackList,
};
use tokio::sync::Notify;

use crate::backend::AppState;

pub struct FakePlainProvider;

#[async_trait]
impl LyricsProvider for FakePlainProvider {
    fn name(&self) -> &str {
        "plain"
    }

    fn group(&self) -> ProviderGroup {
        ProviderGroup::Official
    }

    async fn fetch(&self, _: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
        Ok(Some(Lyrics {
            text: Some("words".into()),
            ..Lyrics::default()
        }))
    }
}

pub fn seed_chain(cx: &mut App) -> Arc<LyricsChain> {
    let chain = Arc::new(LyricsChain::new(vec![Arc::new(FakePlainProvider)]));
    cx.update_global::<AppState, _>(|state, _| state.lyrics = chain.clone());
    chain
}

pub fn seed_cached_lyrics(cx: &mut App) -> Arc<LyricsChain> {
    let chain = seed_chain(cx);
    let query = TrackQuery {
        track_id: 1,
        title: "t".into(),
        artist: "a".into(),
        album: None,
        duration_secs: 1,
        isrc: None,
    };
    let request = AppState::global(cx).spawn({
        let chain = chain.clone();
        async move { chain.fetch(&query, Default::default(), |_| {}).await }
    });
    cx.spawn(async move |_| drop(request.await)).detach();
    chain
}

pub struct FakeAnswerProvider {
    group: ProviderGroup,
    answer: Option<Lyrics>,
    gate: Option<Arc<Notify>>,
}

impl FakeAnswerProvider {
    pub fn new(group: ProviderGroup, answer: Option<Lyrics>) -> Self {
        Self {
            group,
            answer,
            gate: None,
        }
    }
}

#[async_trait]
impl LyricsProvider for FakeAnswerProvider {
    fn name(&self) -> &str {
        "answer"
    }

    fn group(&self) -> ProviderGroup {
        self.group
    }

    async fn fetch(&self, _: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
        if let Some(gate) = &self.gate {
            gate.notified().await;
        }
        Ok(self.answer.clone())
    }
}

struct FakePerTrackProvider;

#[async_trait]
impl LyricsProvider for FakePerTrackProvider {
    fn name(&self) -> &str {
        "per track"
    }

    fn group(&self) -> ProviderGroup {
        ProviderGroup::Official
    }

    async fn fetch(&self, query: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
        Ok(Some(Lyrics {
            provider: Some("Per Track".into()),
            lines: vec![LrcLine::new(1., format!("lyrics of {}", query.track_id))],
            ..Lyrics::default()
        }))
    }
}

pub fn seed_providers(providers: Vec<Arc<dyn LyricsProvider>>, cx: &mut App) -> Arc<LyricsChain> {
    let chain = Arc::new(LyricsChain::new(providers));
    cx.update_global::<AppState, _>(|state, _| state.lyrics = chain.clone());
    chain
}

pub fn seed_per_track_chain(cx: &mut App) {
    seed_providers(vec![Arc::new(FakePerTrackProvider)], cx);
}

pub fn seed_upgrade_chain(first: Lyrics, second: Lyrics, cx: &mut App) -> Arc<Notify> {
    let gate = Arc::new(Notify::new());
    seed_providers(
        vec![
            Arc::new(FakeAnswerProvider::new(
                ProviderGroup::Official,
                Some(first),
            )),
            Arc::new(FakeAnswerProvider {
                group: ProviderGroup::Official,
                answer: Some(second),
                gate: Some(gate.clone()),
            }),
        ],
        cx,
    );
    gate
}

pub fn make_ready_track(store: &LibraryStore, track_id: u64) {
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
}
