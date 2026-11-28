use std::sync::Arc;

use gpui_kit::{App, BorrowAppContext};
use sone_services::async_trait;
use sone_services::lyrics::{
    Lyrics, LyricsChain, LyricsError, LyricsProvider, ProviderGroup, TrackQuery,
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

struct FakeAnswerProvider {
    group: ProviderGroup,
    answer: Lyrics,
    gate: Option<Arc<Notify>>,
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
        Ok(Some(self.answer.clone()))
    }
}

pub fn seed_upgrade_chain(first: Lyrics, second: Lyrics, cx: &mut App) -> Arc<Notify> {
    let gate = Arc::new(Notify::new());
    let chain = LyricsChain::new(vec![
        Arc::new(FakeAnswerProvider {
            group: ProviderGroup::Official,
            answer: first,
            gate: None,
        }),
        Arc::new(FakeAnswerProvider {
            group: ProviderGroup::Official,
            answer: second,
            gate: Some(gate.clone()),
        }),
    ]);
    cx.update_global::<AppState, _>(|state, _| state.lyrics = Arc::new(chain));
    gate
}
