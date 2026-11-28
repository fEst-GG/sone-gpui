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

const REQUEST_GAP: Duration = Duration::from_millis(300);
const BASE_BACKOFF: Duration = Duration::from_secs(60);
const MAX_BACKOFF: Duration = Duration::from_secs(30 * 60);
const FAILURES_BEFORE_PAUSE: usize = 3;

#[derive(Default)]
pub(super) struct Retries {
    account_id: Option<u64>,
    failures: HashMap<u64, (u32, Instant)>,
}

impl Retries {
    fn follow_account(&mut self, account_id: Option<u64>) {
        if self.account_id != account_id {
            self.failures.clear();
            self.account_id = account_id;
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

#[derive(Default)]
struct RunState {
    is_running: bool,
    is_rerun_requested: bool,
    is_retry_scheduled: bool,
}

impl RunState {
    fn request(&mut self) -> bool {
        if self.is_running {
            self.is_rerun_requested = true;
            return false;
        }
        self.is_running = true;
        true
    }

    fn finish(&mut self) -> bool {
        self.is_running = false;
        std::mem::take(&mut self.is_rerun_requested)
    }
}

#[derive(Default)]
struct OfflineLyricsSync {
    run: RunState,
    retries: Arc<Mutex<Retries>>,
}

impl Global for OfflineLyricsSync {}

pub fn sync_offline_lyrics(cx: &mut App) {
    let sync = cx.default_global::<OfflineLyricsSync>();
    if !sync.run.request() {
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
            let step = request.await;
            match step {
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
        let is_timer_wanted = cx.update(|cx| {
            let sync = cx.default_global::<OfflineLyricsSync>();
            let is_rerun_wanted = sync.run.finish();
            let is_timer_wanted = retry_in.is_some() && !sync.run.is_retry_scheduled;
            sync.run.is_retry_scheduled |= is_timer_wanted;
            if is_rerun_wanted {
                sync_offline_lyrics(cx);
            }
            is_timer_wanted
        });
        let Some(delay) = retry_in.filter(|_| is_timer_wanted) else {
            return;
        };
        cx.background_executor().timer(delay).await;
        cx.update(|cx| {
            cx.default_global::<OfflineLyricsSync>()
                .run
                .is_retry_scheduled = false;
            sync_offline_lyrics(cx);
        });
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
        retries.follow_account(account_id);
        let Ok(missing_ids) = store.offline_tracks_without_lyrics(sources.mask()) else {
            return SyncResult::Idle(None);
        };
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
