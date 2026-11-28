use std::sync::Arc;
use std::time::Duration;

use super::super::{
    LrclibProvider, Lyrics, LyricsChain, LyricsError, LyricsProvider, LyricsSources, ProviderGroup,
    TrackQuery,
};
use super::{make_http, make_query, FakeServer, Reply};
use async_trait::async_trait;

const SYNCED: &str = r#"{"id":1,"trackName":"Song","artistName":"Artist","albumName":"Album","duration":200.0,"instrumental":false,"plainLyrics":"one\ntwo","syncedLyrics":"[00:01.00] one\n[00:02.50] two"}"#;

fn provider(server: &FakeServer) -> LrclibProvider {
    LrclibProvider::new(make_http()).with_base_url(server.url.clone())
}

#[tokio::test]
async fn an_exact_match_is_asked_with_the_cleaned_title_album_and_duration() {
    let server = FakeServer::start(|_| Reply::json(200, SYNCED)).await;
    let lyrics = provider(&server)
        .fetch(&make_query("Song (feat. X) - 2011 Remaster", "Artist", 200))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(lyrics.provider.as_deref(), Some("LRCLIB"));
    assert_eq!(lyrics.text.as_deref(), Some("one\ntwo"));
    assert_eq!(lyrics.lines.len(), 2);
    assert_eq!(lyrics.lines[1].time_secs, 2.5);
    assert_eq!(
        server.paths(),
        ["/api/get?track_name=Song&artist_name=Artist&album_name=Album&duration=200"]
    );
}

#[tokio::test]
async fn a_miss_falls_back_to_search_and_takes_the_closest_synced_match() {
    let search = r#"[
        {"trackName":"Song","artistName":"Artist","duration":150.0,"plainLyrics":"wrong length"},
        {"trackName":"Song","artistName":"Artist","duration":201.0,"plainLyrics":"plain only"},
        {"trackName":"Song","artistName":"Artist","duration":202.0,"plainLyrics":"p","syncedLyrics":"[00:03.00] found"}
    ]"#;
    let server = FakeServer::start(move |path| match path.starts_with("/api/get") {
        true => Reply::json(404, r#"{"statusCode":404,"name":"TrackNotFound"}"#),
        false => Reply::json(200, search),
    })
    .await;
    let lyrics = provider(&server)
        .fetch(&make_query("Song", "Artist", 200))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(lyrics.lines[0].text, "found");
    assert_eq!(server.paths().len(), 2);
    assert!(server.paths()[1].starts_with("/api/search?"));
}

#[tokio::test]
async fn nothing_matching_or_an_instrumental_is_a_miss_not_an_error() {
    let server = FakeServer::start(|path| match path.starts_with("/api/get") {
        true => Reply::json(404, "{}"),
        false => Reply::json(
            200,
            r#"[{"trackName":"Other","artistName":"Artist","duration":200.0,"plainLyrics":"x"}]"#,
        ),
    })
    .await;
    let query = make_query("Song", "Artist", 200);
    assert_eq!(provider(&server).fetch(&query).await, Ok(None));

    let instrumental = FakeServer::start(|_| {
        Reply::json(
            200,
            r#"{"trackName":"Song","artistName":"Artist","duration":200.0,"instrumental":true,"plainLyrics":null,"syncedLyrics":null}"#,
        )
    })
    .await;
    assert_eq!(provider(&instrumental).fetch(&query).await, Ok(None));

    let no_duration = FakeServer::start(|_| {
        Reply::json(
            200,
            r#"{"trackName":"Song","artistName":"Artist","duration":null,"plainLyrics":"x"}"#,
        )
    })
    .await;
    let lyrics = provider(&no_duration).fetch(&query).await.unwrap().unwrap();
    assert_eq!(lyrics.text.as_deref(), Some("x"));
}

#[tokio::test]
async fn server_errors_garbage_and_timeouts_are_errors() {
    let query = make_query("Song", "Artist", 200);
    for reply in [
        || Reply::json(500, "{}"),
        || Reply::json(429, "{}"),
        || Reply::json(200, "<html>not json</html>"),
    ] {
        let server = FakeServer::start(move |_| reply()).await;
        assert!(provider(&server).fetch(&query).await.is_err());
    }
    let slow = FakeServer::start(|_| Reply::delayed(Duration::from_millis(500))).await;
    let provider = provider(&slow).with_timeout(Duration::from_millis(50));
    assert!(provider.fetch(&query).await.is_err());
}

struct NullProvider(ProviderGroup);

#[async_trait]
impl LyricsProvider for NullProvider {
    fn name(&self) -> &str {
        "null"
    }

    fn group(&self) -> ProviderGroup {
        self.0
    }

    async fn fetch(&self, _: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
        Ok(None)
    }
}

#[tokio::test]
async fn the_chain_reaches_lrclib_only_with_extras_on() {
    let server = FakeServer::start(|_| Reply::json(200, SYNCED)).await;
    let chain = LyricsChain::new(vec![
        Arc::new(NullProvider(ProviderGroup::Official)),
        Arc::new(provider(&server)),
    ]);
    let query = make_query("Song", "Artist", 200);
    let off = LyricsSources::default();
    let on = LyricsSources {
        uses_extras: true,
        ..off
    };

    assert!(chain.fetch(&query, off, |_| {}).await.lyrics.is_empty());
    assert!(server.paths().is_empty());

    let lyrics = chain.fetch(&query, on, |_| {}).await.lyrics;
    assert_eq!(lyrics.provider.as_deref(), Some("LRCLIB"));
}
