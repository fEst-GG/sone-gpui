use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui_kit::{App, Global};
use sone_core::now_secs;
use sone_services::lyrics::{LyricsChain, LyricsSources};
use sone_store::LibraryStore;
use tidal_client::tidal_api::TidalTrack;

use super::request::{make_query, read_sources};
use super::stored::make_stored;
use crate::backend::AppState;
use crate::settings::{AppSettings, SettingsChanged};

const REQUEST_GAP: Duration = Duration::from_millis(300);
const BASE_BACKOFF: Duration = Duration::from_secs(60);
const MAX_BACKOFF: Duration = Duration::from_secs(30 * 60);
const FAILURES_BEFORE_PAUSE: usize = 3;
const SOURCE_KEYS: [&str; 2] = ["extra_lyrics_sources", "unofficial_lyrics_sources"];

#[derive(Default)]
pub(super) struct Retries {
    account_id: Option<u64>,
    source_mask: Option<u8>,
    failures: HashMap<u64, (u32, Instant)>,
}

impl Retries {
    fn follow(&mut self, account_id: Option<u64>, source_mask: u8) {
        if self.account_id != account_id || self.source_mask != Some(source_mask) {
            self.failures.clear();
            self.account_id = account_id;
            self.source_mask = Some(source_mask);
        }
    }

    fn is_due(&self, track_id: u64, now: Instant) -> bool {
        self.failures
            .get(&track_id)
            .is_none_or(|(_, retry_at)| now >= *retry_at)
    }

    fn record_failure(&mut self, track_id: u64, now: Instant) {
        let count = self.failures.get(&track_id).map_or(0, |(count, _)| *count);
        let delay = BASE_BACKOFF
            .saturating_mul(1 << count.min(16))
            .min(MAX_BACKOFF);
        self.failures.insert(track_id, (count + 1, now + delay));
    }

    fn keep_only(&mut self, track_ids: &[u64]) {
        self.failures.retain(|id, _| track_ids.contains(id));
    }

    fn forget(&mut self, track_id: u64) {
        self.failures.remove(&track_id);
    }

    fn next_due_in(&self, now: Instant) -> Option<Duration> {
        let retry_at = self
            .failures
            .values()
            .map(|(_, retry_at)| *retry_at)
            .min()?;
        Some(retry_at.saturating_duration_since(now))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum SyncResult {
    Success,
    Failure,
    Idle(Option<Duration>),
}

#[derive(Debug, PartialEq, Eq)]
enum TimerOutcome {
    Ignored,
    Run,
    Wait(Instant),
}

#[derive(Default)]
struct RunState {
    is_running: bool,
    is_rerun_requested: bool,
    paused_until: Option<Instant>,
    timer_deadline: Option<Instant>,
}

impl RunState {
    fn request(&mut self, now: Instant) -> bool {
        if self.is_running {
            self.is_rerun_requested = true;
            return false;
        }
        if self.paused_until.is_some_and(|until| now < until) {
            return false;
        }
        self.is_running = true;
        true
    }

    fn finish(&mut self, paused_until: Option<Instant>) -> bool {
        self.is_running = false;
        self.paused_until = paused_until;
        let is_rerun_requested = std::mem::take(&mut self.is_rerun_requested);
        is_rerun_requested && paused_until.is_none()
    }

    fn schedule(&mut self, deadline: Instant) -> bool {
        if self
            .timer_deadline
            .is_some_and(|current| current <= deadline)
        {
            return false;
        }
        self.timer_deadline = Some(deadline);
        true
    }

    fn fire(&mut self, deadline: Instant, now: Instant) -> TimerOutcome {
        if self.timer_deadline != Some(deadline) {
            return TimerOutcome::Ignored;
        }
        if let Some(until) = self.paused_until.filter(|until| now < *until) {
            self.timer_deadline = Some(until);
            return TimerOutcome::Wait(until);
        }
        self.timer_deadline = None;
        self.paused_until = None;
        TimerOutcome::Run
    }
}

#[derive(Default)]
struct OfflineLyricsSync {
    run: RunState,
    retries: Arc<Mutex<Retries>>,
}

impl Global for OfflineLyricsSync {}

pub fn start_offline_lyrics_sync(cx: &mut App) {
    sync_offline_lyrics(cx);
    let Some(settings) = AppSettings::try_global(cx) else {
        return;
    };
    cx.subscribe(&settings, |_, event: &SettingsChanged, cx| {
        let is_source_changed = event
            .keys
            .iter()
            .any(|key| SOURCE_KEYS.contains(&key.as_str()));
        if is_source_changed {
            sync_offline_lyrics(cx);
        }
    })
    .detach();
}

pub fn sync_offline_lyrics(cx: &mut App) {
    let sync = cx.default_global::<OfflineLyricsSync>();
    if !sync.run.request(Instant::now()) {
        return;
    }
    let retries = sync.retries.clone();
    cx.spawn(async move |cx| {
        let mut failure_count = 0;
        let retry_in = loop {
            let retries = retries.clone();
            let request = cx.update(|cx| {
                let sources = read_sources(cx);
                let state = AppState::global(cx);
                let store = state.collection.store().clone();
                let chain = state.lyrics.clone();
                state.spawn(async move {
                    process_next(&store, &chain, &retries, sources, Instant::now()).await
                })
            });
            match request.await {
                Ok(SyncResult::Success) => failure_count = 0,
                Ok(SyncResult::Failure) => {
                    failure_count += 1;
                    if failure_count >= FAILURES_BEFORE_PAUSE {
                        break Some(BASE_BACKOFF);
                    }
                }
                Ok(SyncResult::Idle(next)) => break next,
                Err(_) => break None,
            }
            cx.background_executor().timer(REQUEST_GAP).await;
        };
        let is_paused = failure_count >= FAILURES_BEFORE_PAUSE;
        let deadline = cx.update(|cx| {
            let now = Instant::now();
            let deadline = retry_in.map(|delay| now + delay);
            let sync = cx.default_global::<OfflineLyricsSync>();
            let is_rerun_wanted = sync.run.finish(deadline.filter(|_| is_paused));
            let timer = deadline.filter(|deadline| sync.run.schedule(*deadline));
            if is_rerun_wanted {
                sync_offline_lyrics(cx);
            }
            timer
        });
        let Some(mut deadline) = deadline else {
            return;
        };
        loop {
            cx.background_executor()
                .timer(deadline.saturating_duration_since(Instant::now()))
                .await;
            let outcome = cx.update(|cx| {
                let run = &mut cx.default_global::<OfflineLyricsSync>().run;
                run.fire(deadline, Instant::now())
            });
            match outcome {
                TimerOutcome::Ignored => return,
                TimerOutcome::Wait(next) => deadline = next,
                TimerOutcome::Run => {
                    cx.update(sync_offline_lyrics);
                    return;
                }
            }
        }
    })
    .detach();
}

pub(super) async fn process_next(
    store: &LibraryStore,
    chain: &LyricsChain,
    retries: &Mutex<Retries>,
    sources: LyricsSources,
    now: Instant,
) -> SyncResult {
    let account_id = store
        .account()
        .ok()
        .flatten()
        .map(|account| account.user_id);
    let track_id = {
        let mut retries = retries.lock().unwrap_or_else(|e| e.into_inner());
        retries.follow(account_id, sources.mask());
        let Ok(missing_ids) = store.offline_tracks_without_lyrics(sources.mask()) else {
            return SyncResult::Idle(None);
        };
        retries.keep_only(&missing_ids);
        let due_id = missing_ids.into_iter().find(|id| retries.is_due(*id, now));
        match due_id {
            Some(id) => id,
            None => return SyncResult::Idle(retries.next_due_in(now)),
        }
    };
    let track = store
        .offline_track_item(track_id)
        .ok()
        .flatten()
        .and_then(|item| serde_json::from_value::<TidalTrack>(item).ok());
    let outcome = match track {
        Some(track) => Some(chain.fetch(&make_query(&track), sources, |_| {}).await),
        None => None,
    };
    let is_stored = outcome.as_ref().is_some_and(|outcome| {
        outcome.is_complete
            && store
                .save_offline_lyrics(track_id, &make_stored(&outcome.lyrics, sources), now_secs())
                .unwrap_or(false)
    });
    let mut retries = retries.lock().unwrap_or_else(|e| e.into_inner());
    match is_stored {
        true => {
            retries.forget(track_id);
            SyncResult::Success
        }
        false => {
            retries.record_failure(track_id, now);
            SyncResult::Failure
        }
    }
}

#[cfg(test)]
mod tests;
