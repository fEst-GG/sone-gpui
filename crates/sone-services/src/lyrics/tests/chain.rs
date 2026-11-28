use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use tokio::sync::Notify;

use super::super::chain::CACHE_TTL;
use super::super::{
    Lyrics, LyricsChain, LyricsError, LyricsProvider, LyricsSources, ProviderGroup, TrackQuery,
};
use super::{make_plain, make_query, make_synced, make_words};

struct FakeProvider {
    name: &'static str,
    group: ProviderGroup,
    answer: Result<Option<Lyrics>, LyricsError>,
    gate: Option<Arc<Notify>>,
    calls: Arc<AtomicUsize>,
}

struct Handle {
    provider: Arc<dyn LyricsProvider>,
    calls: Arc<AtomicUsize>,
    gate: Arc<Notify>,
}

fn make_fake(
    name: &'static str,
    group: ProviderGroup,
    answer: Result<Option<Lyrics>, LyricsError>,
    is_gated: bool,
) -> Handle {
    let calls = Arc::new(AtomicUsize::new(0));
    let gate = Arc::new(Notify::new());
    let provider = Arc::new(FakeProvider {
        name,
        group,
        answer,
        gate: is_gated.then(|| gate.clone()),
        calls: calls.clone(),
    });
    Handle {
        provider,
        calls,
        gate,
    }
}

#[async_trait]
impl LyricsProvider for FakeProvider {
    fn name(&self) -> &str {
        self.name
    }

    fn group(&self) -> ProviderGroup {
        self.group
    }

    async fn fetch(&self, _: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(gate) = &self.gate {
            gate.notified().await;
        }
        self.answer.clone()
    }
}

fn make_failure() -> Result<Option<Lyrics>, LyricsError> {
    Err(LyricsError("down".into()))
}

fn make_all_sources() -> LyricsSources {
    LyricsSources {
        uses_extras: true,
        uses_unofficial: true,
    }
}

fn make_chain(handles: &[&Handle]) -> LyricsChain {
    LyricsChain::new(
        handles
            .iter()
            .map(|handle| handle.provider.clone())
            .collect(),
    )
}

fn read_provider(lyrics: &Lyrics) -> &str {
    lyrics.provider.as_deref().unwrap()
}

#[tokio::test]
async fn the_first_answer_is_shown_at_once_and_a_better_one_replaces_it() {
    let slow = make_fake(
        "slow",
        ProviderGroup::Extra,
        Ok(Some(make_synced("slow"))),
        true,
    );
    let fast = make_fake(
        "fast",
        ProviderGroup::Official,
        Ok(Some(make_plain("fast"))),
        false,
    );
    let chain = make_chain(&[&slow, &fast]);
    let seen = Mutex::new(Vec::new());

    let outcome = chain
        .fetch(&make_query("T", "A", 100), make_all_sources(), |lyrics| {
            seen.lock().unwrap().push(read_provider(lyrics).to_string());
            slow.gate.notify_one();
        })
        .await;

    assert_eq!(*seen.lock().unwrap(), ["fast", "slow"]);
    assert_eq!(read_provider(&outcome.lyrics), "slow");
    assert!(outcome.is_complete);
}

#[tokio::test]
async fn word_synced_beats_line_synced_beats_plain() {
    let plain = make_fake(
        "plain",
        ProviderGroup::Official,
        Ok(Some(make_plain("plain"))),
        false,
    );
    let line = make_fake(
        "line",
        ProviderGroup::Extra,
        Ok(Some(make_synced("line"))),
        true,
    );
    let words = make_fake(
        "words",
        ProviderGroup::Unofficial,
        Ok(Some(make_words("words"))),
        true,
    );
    let chain = make_chain(&[&plain, &line, &words]);
    let seen = Mutex::new(Vec::new());

    let outcome = chain
        .fetch(&make_query("T", "A", 100), make_all_sources(), |lyrics| {
            let mut seen = seen.lock().unwrap();
            seen.push(read_provider(lyrics).to_string());
            match seen.len() {
                1 => line.gate.notify_one(),
                _ => words.gate.notify_one(),
            }
        })
        .await;

    assert_eq!(*seen.lock().unwrap(), ["plain", "line", "words"]);
    assert_eq!(read_provider(&outcome.lyrics), "words");
}

#[tokio::test]
async fn an_equal_quality_answer_that_arrives_later_does_not_replace_the_earlier_one() {
    let early = make_fake(
        "early",
        ProviderGroup::Extra,
        Ok(Some(make_synced("early"))),
        false,
    );
    let late = make_fake(
        "late",
        ProviderGroup::Official,
        Ok(Some(make_synced("late"))),
        true,
    );
    let chain = make_chain(&[&late, &early]);
    let count = AtomicUsize::new(0);

    let outcome = chain
        .fetch(&make_query("T", "A", 100), make_all_sources(), |_| {
            count.fetch_add(1, Ordering::SeqCst);
            late.gate.notify_one();
        })
        .await;

    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert_eq!(read_provider(&outcome.lyrics), "early");
}

#[tokio::test]
async fn a_word_synced_answer_ends_the_wait_for_slower_providers() {
    let words = make_fake(
        "words",
        ProviderGroup::Extra,
        Ok(Some(make_words("words"))),
        false,
    );
    let stuck = make_fake("stuck", ProviderGroup::Official, Ok(None), true);
    let chain = make_chain(&[&stuck, &words]);

    let outcome = chain
        .fetch(&make_query("T", "A", 100), make_all_sources(), |_| {})
        .await;

    assert_eq!(read_provider(&outcome.lyrics), "words");
    assert!(outcome.is_complete);
    assert!(chain.read_cached(7, make_all_sources()).is_some());
}

#[tokio::test]
async fn disabled_groups_are_not_asked() {
    let official = make_fake("tidal", ProviderGroup::Official, Ok(None), false);
    let extra = make_fake(
        "extra",
        ProviderGroup::Extra,
        Ok(Some(make_synced("extra"))),
        false,
    );
    let unofficial = make_fake(
        "un",
        ProviderGroup::Unofficial,
        Ok(Some(make_synced("un"))),
        false,
    );
    let chain = make_chain(&[&official, &extra, &unofficial]);
    let extras_only = LyricsSources {
        uses_extras: true,
        uses_unofficial: false,
    };

    let outcome = chain
        .fetch(&make_query("T", "A", 100), extras_only, |_| {})
        .await;
    assert_eq!(read_provider(&outcome.lyrics), "extra");
    assert_eq!(unofficial.calls.load(Ordering::SeqCst), 0);

    let outcome = chain
        .fetch(&make_query("T", "A", 101), LyricsSources::default(), |_| {})
        .await;
    assert!(outcome.lyrics.is_empty());
    assert_eq!(extra.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn an_answer_found_while_another_provider_failed_is_shown_but_not_cached() {
    let broken = make_fake("tidal", ProviderGroup::Official, make_failure(), false);
    let extra = make_fake(
        "extra",
        ProviderGroup::Extra,
        Ok(Some(make_synced("extra"))),
        false,
    );
    let chain = make_chain(&[&broken, &extra]);

    let outcome = chain
        .fetch(&make_query("T", "A", 100), make_all_sources(), |_| {})
        .await;
    assert_eq!(read_provider(&outcome.lyrics), "extra");
    assert!(!outcome.is_complete);
    assert_eq!(chain.read_cached(7, make_all_sources()), None);

    chain
        .fetch(&make_query("T", "A", 100), make_all_sources(), |_| {})
        .await;
    assert_eq!(broken.calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_word_synced_answer_is_final_even_when_another_provider_failed() {
    let broken = make_fake("tidal", ProviderGroup::Official, make_failure(), false);
    let words = make_fake(
        "words",
        ProviderGroup::Extra,
        Ok(Some(make_words("words"))),
        false,
    );
    let chain = make_chain(&[&broken, &words]);

    let outcome = chain
        .fetch(&make_query("T", "A", 100), make_all_sources(), |_| {})
        .await;

    assert!(outcome.is_complete);
    assert!(chain.read_cached(7, make_all_sources()).is_some());
}

#[tokio::test]
async fn nothing_found_by_everyone_is_cached_and_a_cached_answer_asks_nobody() {
    let first = make_fake("tidal", ProviderGroup::Official, Ok(None), false);
    let chain = make_chain(&[&first]);
    let outcome = chain
        .fetch(&make_query("T", "A", 100), make_all_sources(), |_| {})
        .await;
    assert!(outcome.lyrics.is_empty() && outcome.is_complete);

    chain
        .fetch(&make_query("T", "A", 100), make_all_sources(), |_| {})
        .await;
    assert_eq!(first.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn the_cache_is_per_track_and_per_sources_and_can_be_cleared() {
    let official = make_fake(
        "tidal",
        ProviderGroup::Official,
        Ok(Some(make_synced("tidal"))),
        false,
    );
    let chain = make_chain(&[&official]);
    chain
        .fetch(&make_query("T", "A", 100), make_all_sources(), |_| {})
        .await;
    assert!(chain.read_cached(7, make_all_sources()).is_some());
    assert!(chain.read_cached(7, LyricsSources::default()).is_none());
    assert!(chain.read_cached(8, make_all_sources()).is_none());
    chain.clear_cache();
    assert!(chain.read_cached(7, make_all_sources()).is_none());
}

#[test]
fn cached_lyrics_expire_and_are_dropped_by_the_next_insert() {
    let chain = LyricsChain::new(Vec::new());
    let start = Instant::now();
    chain.insert(1, make_all_sources(), make_plain("a"), start);
    assert!(chain
        .get(
            1,
            make_all_sources(),
            start + CACHE_TTL - Duration::from_secs(1)
        )
        .is_some());
    assert!(chain
        .get(1, make_all_sources(), start + CACHE_TTL)
        .is_none());
    chain.insert(2, make_all_sources(), make_plain("a"), start + CACHE_TTL);
    assert_eq!(chain.lock().len(), 1);
}

#[test]
fn the_sources_mask_lists_the_enabled_groups() {
    assert_eq!(LyricsSources::default().mask(), 1);
    assert_eq!(make_all_sources().mask(), 7);
    let unofficial = LyricsSources {
        uses_extras: false,
        uses_unofficial: true,
    };
    assert_eq!(unofficial.mask(), 5);
}
