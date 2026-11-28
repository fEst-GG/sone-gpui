use std::sync::Arc;

use gpui_kit::{App, BorrowAppContext};
use sone_services::async_trait;
use sone_services::lyrics::{Lyrics, LyricsChain, LyricsError, LyricsProvider, TrackQuery};

use crate::backend::AppState;

pub struct FakePlainProvider;

#[async_trait]
impl LyricsProvider for FakePlainProvider {
    fn name(&self) -> &str {
        "plain"
    }

    async fn fetch(&self, _: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
        Ok(Some(Lyrics {
            text: Some("words".into()),
            ..Lyrics::default()
        }))
    }
}

pub fn seed_chain(cx: &mut App) -> Arc<LyricsChain> {
    let chain = Arc::new(LyricsChain::new(Arc::new(FakePlainProvider), Vec::new()));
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
        async move { chain.fetch(&query, true).await }
    });
    cx.spawn(async move |_| drop(request.await)).detach();
    chain
}
