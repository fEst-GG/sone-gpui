use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;

use super::super::chain::CACHE_TTL;
use super::super::{Lyrics, LyricsChain, LyricsError, LyricsProvider, TrackQuery};
use super::{make_plain, make_query, make_synced};

struct FakeProvider {
    name: &'static str,
    answer: Result<Option<Lyrics>, LyricsError>,
    calls: Arc<AtomicUsize>,
}

impl FakeProvider {
    fn spawn(
        name: &'static str,
        answer: Result<Option<Lyrics>, LyricsError>,
    ) -> (Arc<dyn LyricsProvider>, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(Self {
            name,
            answer,
            calls: calls.clone(),
        });
        (provider, calls)
    }
}

#[async_trait]
impl LyricsProvider for FakeProvider {
    fn name(&self) -> &str {
        self.name
    }

    async fn fetch(&self, _: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.answer.clone()
    }
}

fn make_failure() -> Result<Option<Lyrics>, LyricsError> {
    Err(LyricsError("down".into()))
}

fn read_provider(lyrics: &Lyrics) -> &str {
    lyrics.provider.as_deref().unwrap()
}

#[tokio::test]
async fn the_first_synced_result_wins_and_later_providers_are_not_asked() {
    let (primary, _) = FakeProvider::spawn("tidal", Ok(Some(make_synced("tidal"))));
    let (extra, extra_calls) = FakeProvider::spawn("extra", Ok(Some(make_synced("extra"))));
    let chain = LyricsChain::new(primary, vec![extra]);
    let lyrics = chain.fetch(&make_query("T", "A", 100), true).await.unwrap();
    assert_eq!(read_provider(&lyrics), "tidal");
    assert_eq!(extra_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn synced_lyrics_from_an_extra_beat_plain_lyrics_from_tidal() {
    let (primary, _) = FakeProvider::spawn("tidal", Ok(Some(make_plain("tidal"))));
    let (first, _) = FakeProvider::spawn("first", Ok(None));
    let (second, _) = FakeProvider::spawn("second", Ok(Some(make_synced("second"))));
    let chain = LyricsChain::new(primary, vec![first, second]);
    let lyrics = chain.fetch(&make_query("T", "A", 100), true).await.unwrap();
    assert_eq!(read_provider(&lyrics), "second");
    assert!(lyrics.is_synced());
}

#[tokio::test]
async fn without_synced_lyrics_the_first_plain_result_is_kept() {
    let (primary, _) = FakeProvider::spawn("tidal", Ok(None));
    let (first, _) = FakeProvider::spawn("first", Ok(Some(make_plain("first"))));
    let (second, _) = FakeProvider::spawn("second", Ok(Some(make_plain("second"))));
    let chain = LyricsChain::new(primary, vec![first, second]);
    let lyrics = chain.fetch(&make_query("T", "A", 100), true).await.unwrap();
    assert_eq!(read_provider(&lyrics), "first");
}

#[tokio::test]
async fn a_failing_provider_is_skipped_and_the_next_one_answers() {
    let (primary, _) = FakeProvider::spawn("tidal", make_failure());
    let (extra, _) = FakeProvider::spawn("extra", Ok(Some(make_synced("extra"))));
    let chain = LyricsChain::new(primary, vec![extra]);
    let lyrics = chain.fetch(&make_query("T", "A", 100), true).await.unwrap();
    assert_eq!(read_provider(&lyrics), "extra");
}

#[tokio::test]
async fn turning_extras_off_asks_tidal_only() {
    let (primary, primary_calls) = FakeProvider::spawn("tidal", Ok(None));
    let (extra, extra_calls) = FakeProvider::spawn("extra", Ok(Some(make_synced("extra"))));
    let chain = LyricsChain::new(primary, vec![extra]);
    let lyrics = chain
        .fetch(&make_query("T", "A", 100), false)
        .await
        .unwrap();
    assert!(lyrics.is_empty());
    assert_eq!(primary_calls.load(Ordering::SeqCst), 1);
    assert_eq!(extra_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn nothing_found_is_cached_but_only_failures_are_not() {
    let (primary, primary_calls) = FakeProvider::spawn("tidal", Ok(None));
    let chain = LyricsChain::new(primary, Vec::new());
    chain.fetch(&make_query("T", "A", 100), true).await.unwrap();
    assert_eq!(chain.read_cached(7, true), Some(Lyrics::default()));
    assert_eq!(primary_calls.load(Ordering::SeqCst), 1);

    let (primary, _) = FakeProvider::spawn("tidal", make_failure());
    let (extra, _) = FakeProvider::spawn("extra", make_failure());
    let chain = LyricsChain::new(primary, vec![extra]);
    let error = chain
        .fetch(&make_query("T", "A", 100), true)
        .await
        .unwrap_err();
    assert_eq!(error, LyricsError("down".into()));
    assert_eq!(chain.read_cached(7, true), None);
}

#[tokio::test]
async fn the_cache_is_per_track_and_per_extras_choice_and_can_be_cleared() {
    let (primary, _) = FakeProvider::spawn("tidal", Ok(Some(make_synced("tidal"))));
    let chain = LyricsChain::new(primary, Vec::new());
    chain.fetch(&make_query("T", "A", 100), true).await.unwrap();
    assert!(chain.read_cached(7, true).is_some());
    assert!(chain.read_cached(7, false).is_none());
    assert!(chain.read_cached(8, true).is_none());
    chain.clear_cache();
    assert!(chain.read_cached(7, true).is_none());
}

#[test]
fn cached_lyrics_expire_and_are_dropped_by_the_next_insert() {
    let (primary, _) = FakeProvider::spawn("tidal", Ok(None));
    let chain = LyricsChain::new(primary, Vec::new());
    let start = Instant::now();
    chain.insert(1, true, make_plain("a"), start);
    assert!(chain
        .get(1, true, start + CACHE_TTL - Duration::from_secs(1))
        .is_some());
    assert!(chain.get(1, true, start + CACHE_TTL).is_none());
    chain.insert(2, true, make_plain("a"), start + CACHE_TTL);
    assert_eq!(chain.lock().len(), 1);
}
