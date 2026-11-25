use std::collections::HashSet;

use sone_core::now_secs;
use sone_store::CoverKey;
use tokio::task::JoinError;
use tokio::time::Instant;

use super::DownloadQueue;
use crate::download::{CoverDownload, CoverReport};
use crate::event::OfflineEvent;
use crate::OfflineError;

const COVER_EVENT_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
const MAX_COVER_RETRY_SECS: u64 = 6 * 60 * 60;
const ATTEMPTS_BEFORE_ABSENT: u32 = 5;
const ABSENT_COVER_RETRY_SECS: u64 = 7 * 24 * 60 * 60;

impl DownloadQueue {
    pub(super) fn start_covers(&mut self) -> Result<(), OfflineError> {
        let is_paused = self
            .paused_until
            .is_some_and(|until| tokio::time::Instant::now() < until);
        let parallel_count = self.context.options.parallel_count;
        let is_rate_limited = now_secs() < self.cover_paused_until_secs;
        if is_paused
            || is_rate_limited
            || self.cover_tasks.len() >= parallel_count
            || !self.accept_key()?
        {
            return Ok(());
        }
        let in_flight: HashSet<&CoverKey> = self.cover_tasks.values().collect();
        let limit = parallel_count + in_flight.len();
        let store = self.context.collection.store();
        let due_keys = store.list_due_covers(now_secs(), limit)?;
        let free_count = parallel_count - self.cover_tasks.len();
        let keys: Vec<_> = due_keys
            .into_iter()
            .filter(|key| !in_flight.contains(key))
            .take(free_count)
            .collect();
        for key in keys {
            let download = CoverDownload {
                context: self.context.clone(),
                key: key.clone(),
            };
            let task = self.cover_downloads.spawn(download.run());
            self.cover_tasks.insert(task.id(), key);
        }
        Ok(())
    }

    pub(super) fn recover_crashed_cover(&mut self, error: &JoinError) {
        log::error!("[offline] a cover download crashed: {error}");
        if let Some(key) = self.cover_tasks.remove(&error.id()) {
            let result = Err(OfflineError::Crashed);
            self.finish_cover(CoverReport { key, result });
        }
    }

    pub(super) fn finish_cover(&mut self, report: CoverReport) {
        self.cover_tasks.retain(|_, key| *key != report.key);
        let is_changed = match &report.result {
            Ok(()) => self.is_cover_event_due(),
            Err(error) => match self.handle_cover_failure(&report.key, error) {
                Ok(()) => true,
                Err(e) => {
                    log::warn!("[offline] {e}");
                    false
                }
            },
        };
        if self.cover_tasks.is_empty() {
            self.reconcile_covers();
        }
        if is_changed {
            self.last_cover_event_at = Some(Instant::now());
            self.context.emit(OfflineEvent::Changed);
        }
    }

    fn is_cover_event_due(&self) -> bool {
        let is_recent = self
            .last_cover_event_at
            .is_some_and(|at| at.elapsed() < COVER_EVENT_INTERVAL);
        !is_recent || self.cover_tasks.is_empty()
    }

    fn handle_cover_failure(
        &mut self,
        key: &CoverKey,
        error: &OfflineError,
    ) -> Result<(), OfflineError> {
        let store = self.context.collection.store();
        if let OfflineError::MediaStatus(404 | 410) = error {
            let retry_at_secs = now_secs() + ABSENT_COVER_RETRY_SECS;
            store.mark_offline_cover_absent(key, &error.to_string(), retry_at_secs)?;
            return Ok(());
        }
        log::warn!(
            "[offline] cover {} was not downloaded: {error}",
            key.cover_id
        );
        let attempts = store.offline_cover_attempts(key)?;
        let is_rejection = matches!(error, OfflineError::MediaStatus(_) | OfflineError::NotImage);
        if is_rejection && attempts + 1 >= ATTEMPTS_BEFORE_ABSENT {
            let retry_at_secs = now_secs() + ABSENT_COVER_RETRY_SECS;
            store.mark_offline_cover_absent(key, &error.to_string(), retry_at_secs)?;
            return Ok(());
        }
        let delay_secs = match error {
            OfflineError::RateLimited { retry_secs } => {
                self.cover_paused_until_secs =
                    self.cover_paused_until_secs.max(now_secs() + *retry_secs);
                *retry_secs
            }
            _ => {
                let track_retry_secs = self.context.options.track_retry_secs;
                let backoff_secs = track_retry_secs.saturating_mul(1 << attempts.min(16));
                backoff_secs.min(MAX_COVER_RETRY_SECS)
            }
        };
        store.fail_offline_cover(key, &error.to_string(), now_secs() + delay_secs)?;
        Ok(())
    }
}
