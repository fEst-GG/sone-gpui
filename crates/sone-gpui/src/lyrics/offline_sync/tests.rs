use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use sone_services::async_trait;
use sone_services::lyrics::{
    Lyrics, LyricsChain, LyricsError, LyricsProvider, LyricsSources, ProviderGroup, TrackQuery,
};
use sone_store::{
    Account, LibraryStore, ListedTrack, OfflineCollection, OfflineMedia, PartialFile, TrackList,
};

use super::{process_next, Retries, RunState, SyncResult, TimerOutcome, BASE_BACKOFF};
use crate::lyrics::test_support::FakePlainProvider;

struct FakeSwitchProvider {
    group: ProviderGroup,
    is_failing: Arc<AtomicBool>,
    answer: Option<Lyrics>,
    calls: Arc<AtomicUsize>,
}

#[async_trait]
impl LyricsProvider for FakeSwitchProvider {
    fn name(&self) -> &str {
        "switch"
    }

    fn group(&self) -> ProviderGroup {
        self.group
    }

    async fn fetch(&self, _: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match self.is_failing.load(Ordering::SeqCst) {
            true => Err(LyricsError("offline".into())),
            false => Ok(self.answer.clone()),
        }
    }
}

struct Switch {
    is_failing: Arc<AtomicBool>,
    calls: Arc<AtomicUsize>,
}

fn make_provider(
    group: ProviderGroup,
    is_failing: bool,
    answer: Option<Lyrics>,
) -> (Arc<dyn LyricsProvider>, Switch) {
    let switch = Switch {
        is_failing: Arc::new(AtomicBool::new(is_failing)),
        calls: Arc::new(AtomicUsize::new(0)),
    };
    let provider = FakeSwitchProvider {
        group,
        is_failing: switch.is_failing.clone(),
        answer,
        calls: switch.calls.clone(),
    };
    (Arc::new(provider), switch)
}

fn make_plain() -> Lyrics {
    Lyrics {
        text: Some("words".into()),
        ..Lyrics::default()
    }
}

fn make_store_with_ready_track(track_id: u64) -> LibraryStore {
    let store = LibraryStore::open_in_memory().unwrap();
    store
        .set_account(&Account {
            user_id: 1,
            country_code: "DE".into(),
        })
        .unwrap();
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

fn make_extras_only() -> LyricsSources {
    LyricsSources {
        uses_extras: true,
        uses_unofficial: false,
    }
}

#[tokio::test]
async fn a_downloaded_track_gets_the_lyrics_of_the_chain_stored_with_it() {
    let store = make_store_with_ready_track(5);
    let chain = LyricsChain::new(vec![Arc::new(FakePlainProvider)]);
    let retries = Mutex::default();

    let step = process_next(&store, &chain, &retries, make_extras_only(), Instant::now()).await;

    assert_eq!(step, SyncResult::Success);
    let stored = store.offline_lyrics(5).unwrap().unwrap();
    assert_eq!(stored.text.as_deref(), Some("words"));
    assert_eq!((stored.source_bit, stored.asked_mask), (1, 3));
    let step = process_next(&store, &chain, &retries, make_extras_only(), Instant::now()).await;
    assert_eq!(step, SyncResult::Idle(None));
}

#[tokio::test]
async fn a_failed_request_stores_nothing_waits_out_its_delay_and_succeeds_when_the_network_returns()
{
    let store = make_store_with_ready_track(5);
    let (provider, switch) = make_provider(ProviderGroup::Official, true, Some(make_plain()));
    let chain = LyricsChain::new(vec![provider]);
    let retries = Mutex::default();
    let start = Instant::now();

    assert_eq!(
        process_next(&store, &chain, &retries, make_extras_only(), start).await,
        SyncResult::Failure
    );
    assert_eq!(store.offline_lyrics(5).unwrap(), None);

    let step = process_next(&store, &chain, &retries, make_extras_only(), start).await;
    assert_eq!(step, SyncResult::Idle(Some(BASE_BACKOFF)));
    assert_eq!(switch.calls.load(Ordering::SeqCst), 1);

    switch.is_failing.store(false, Ordering::SeqCst);
    let later = start + BASE_BACKOFF;
    let step = process_next(&store, &chain, &retries, make_extras_only(), later).await;
    assert_eq!(step, SyncResult::Success);
    assert!(store.offline_lyrics(5).unwrap().is_some());
}

#[tokio::test]
async fn the_delay_after_a_failure_grows_and_stops_at_a_limit() {
    let mut retries = Retries::default();
    let start = Instant::now();
    let mut delays = Vec::new();
    for _ in 0..8 {
        retries.record_failure(5, start);
        delays.push(retries.next_due_in(start).unwrap());
    }
    assert_eq!(delays[0], BASE_BACKOFF);
    assert_eq!(delays[1], BASE_BACKOFF * 2);
    assert_eq!(delays[7], super::MAX_BACKOFF);
}

#[tokio::test]
async fn an_answer_found_while_another_source_failed_is_not_stored() {
    let store = make_store_with_ready_track(5);
    let (broken, _) = make_provider(ProviderGroup::Official, true, None);
    let (extra, _) = make_provider(ProviderGroup::Extra, false, Some(make_plain()));
    let chain = LyricsChain::new(vec![broken, extra]);

    let step = process_next(
        &store,
        &chain,
        &Mutex::default(),
        make_extras_only(),
        Instant::now(),
    )
    .await;

    assert_eq!(step, SyncResult::Failure);
    assert_eq!(store.offline_lyrics(5).unwrap(), None);
}

#[tokio::test]
async fn nothing_found_is_stored_as_empty_and_asked_again_only_for_newly_enabled_sources() {
    let store = make_store_with_ready_track(5);
    let (official, _) = make_provider(ProviderGroup::Official, false, None);
    let (extra, extra_switch) = make_provider(ProviderGroup::Extra, false, Some(make_plain()));
    let chain = LyricsChain::new(vec![official, extra]);
    let retries = Mutex::default();
    let off = LyricsSources::default();

    let step = process_next(&store, &chain, &retries, off, Instant::now()).await;
    assert_eq!(step, SyncResult::Success);
    assert_eq!(extra_switch.calls.load(Ordering::SeqCst), 0);
    assert!(store.offline_lyrics(5).unwrap().unwrap().is_empty());
    let step = process_next(&store, &chain, &retries, off, Instant::now()).await;
    assert_eq!(step, SyncResult::Idle(None));

    let step = process_next(&store, &chain, &retries, make_extras_only(), Instant::now()).await;
    assert_eq!(step, SyncResult::Success);
    assert_eq!(extra_switch.calls.load(Ordering::SeqCst), 1);
    let stored = store.offline_lyrics(5).unwrap().unwrap();
    assert_eq!(
        (stored.text.as_deref(), stored.source_bit),
        (Some("words"), 2)
    );
}

#[test]
fn a_new_account_forgets_the_pending_delays() {
    let mut retries = Retries::default();
    let now = Instant::now();
    retries.follow(Some(1), 1);
    retries.record_failure(5, now);
    retries.follow(Some(1), 1);
    assert!(!retries.is_due(5, now));

    retries.follow(Some(2), 1);

    assert!(retries.is_due(5, now));
    assert_eq!(retries.next_due_in(now), None);
}

#[test]
fn a_request_made_while_a_run_is_active_asks_for_one_more_run_after_it() {
    let now = Instant::now();
    let mut run = RunState::default();
    assert!(run.request(now));
    assert!(!run.request(now));
    assert!(!run.request(now));
    assert!(run.finish(None));
    assert!(run.request(now));
    assert!(!run.finish(None));
    assert!(run.request(now));
}

#[test]
fn a_pause_keeps_the_requested_rerun_until_its_timer_fires() {
    let now = Instant::now();
    let until = now + BASE_BACKOFF;
    let mut run = RunState::default();
    assert!(run.request(now));
    assert!(!run.request(now));

    assert!(!run.finish(Some(until)));
    assert!(!run.request(now + Duration::from_secs(1)));
    assert!(run.schedule(until));
    assert_eq!(run.fire(until, until), TimerOutcome::Run);
    assert!(run.request(until));
}

#[test]
fn an_earlier_retry_timer_does_not_end_the_pause_and_waits_for_its_end() {
    let now = Instant::now();
    let early = now + Duration::from_secs(10);
    let until = now + BASE_BACKOFF;
    let mut run = RunState::default();
    assert!(run.request(now));
    run.finish(Some(until));
    assert!(run.schedule(early));

    assert_eq!(run.fire(early, early), TimerOutcome::Wait(until));
    assert!(!run.request(early));
    assert_eq!(run.fire(early, until), TimerOutcome::Ignored);
    assert_eq!(run.fire(until, until), TimerOutcome::Run);
    assert!(run.request(until));
}

#[tokio::test]
async fn turning_a_source_off_retries_tracks_that_waited_for_the_old_sources() {
    let store = make_store_with_ready_track(5);
    let (provider, switch) = make_provider(ProviderGroup::Official, true, Some(make_plain()));
    let chain = LyricsChain::new(vec![provider]);
    let retries: Mutex<Retries> = Mutex::default();
    let now = Instant::now();
    let step = process_next(&store, &chain, &retries, make_extras_only(), now).await;
    assert_eq!(step, SyncResult::Failure);

    let step = process_next(&store, &chain, &retries, LyricsSources::default(), now).await;

    assert_eq!(step, SyncResult::Failure);
    assert_eq!(switch.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn an_earlier_backoff_replaces_a_later_timer_and_the_stale_timer_ignores_itself() {
    let now = Instant::now();
    let late = now + Duration::from_secs(1800);
    let early = now + BASE_BACKOFF;
    let mut run = RunState::default();

    assert!(run.schedule(late));
    assert!(!run.schedule(late + Duration::from_secs(5)));
    assert!(run.schedule(early));
    assert!(!run.schedule(early));

    assert_eq!(run.fire(late, now), TimerOutcome::Ignored);
    assert_eq!(run.fire(early, early), TimerOutcome::Run);
    assert_eq!(run.fire(early, early), TimerOutcome::Ignored);
    assert!(run.schedule(late));
}

#[tokio::test]
async fn delays_of_tracks_that_are_no_longer_missing_do_not_keep_the_loop_awake() {
    let store = make_store_with_ready_track(5);
    let chain = LyricsChain::new(vec![Arc::new(FakePlainProvider)]);
    let retries: Mutex<Retries> = Mutex::default();
    let start = Instant::now();
    let later = start + BASE_BACKOFF * 2;
    let step = process_next(&store, &chain, &retries, make_extras_only(), start).await;
    assert_eq!(step, SyncResult::Success);
    retries.lock().unwrap().record_failure(99, start);

    let step = process_next(&store, &chain, &retries, make_extras_only(), later).await;

    assert_eq!(step, SyncResult::Idle(None));
}

#[test]
fn due_times_follow_the_recorded_failures() {
    let mut retries = Retries::default();
    let start = Instant::now();
    assert!(retries.is_due(5, start));
    retries.record_failure(5, start);
    assert!(!retries.is_due(5, start + Duration::from_secs(59)));
    assert!(retries.is_due(5, start + BASE_BACKOFF));
    retries.forget(5);
    assert!(retries.is_due(5, start));
    assert_eq!(retries.next_due_in(start), None);
}
