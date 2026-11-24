use std::time::Duration;

use sone_core::{now_secs, ErrorKind};
use sone_store::{OfflineState, StoreError};
use tokio::task::JoinError;

use super::DownloadQueue;
use crate::download::DownloadReport;
use crate::event::{OfflineEvent, PauseReason};
use crate::OfflineError;

const MAX_NETWORK_RETRY: Duration = Duration::from_secs(2 * 60);
const FAILURES_BEFORE_PAUSE: u32 = 3;
const INTERRUPTIONS_BEFORE_FAILURE: u32 = 3;
const MAX_TRACK_RETRY_SECS: u64 = 6 * 60 * 60;
const UNAVAILABLE_RETRY_SECS: u64 = 7 * 24 * 60 * 60;

impl DownloadQueue {
    pub(super) fn recover_crashed_download(&mut self, error: &JoinError) {
        log::error!("[offline] a download crashed: {error}");
        let Some(track_id) = self.task_track_ids.remove(&error.id()) else {
            return;
        };
        let track = self.context.collection.store().offline_track(track_id);
        self.finish_download(DownloadReport {
            track_id,
            file_id: track.ok().flatten().and_then(|track| track.file_id),
            result: Err(OfflineError::Crashed),
        });
    }

    pub(super) fn finish_download(&mut self, report: DownloadReport) {
        self.cancel_signals.remove(&report.track_id);
        self.task_track_ids
            .retain(|_, track_id| *track_id != report.track_id);
        let result = match &report.result {
            Ok(()) => {
                self.network_retry = self.context.options.network_retry;
                self.failures_in_a_row = 0;
                self.interruptions.remove(&report.track_id);
                if self.paused_until.is_none() {
                    self.context.set_pause(None);
                }
                Ok(())
            }
            Err(error) => self.handle_failure(&report, error),
        };
        if let Err(e) = result {
            log::warn!("[offline] {e}");
        }
        self.remove_unknown_file(&report);
        self.context.emit(OfflineEvent::Changed);
    }

    fn handle_failure(
        &mut self,
        report: &DownloadReport,
        error: &OfflineError,
    ) -> Result<(), StoreError> {
        let track_id = report.track_id;
        let store = self.context.collection.store().clone();
        let options = self.context.options.clone();
        match error {
            OfflineError::Cancelled => return store.requeue_offline_track(track_id),
            OfflineError::RateLimited { retry_secs } => {
                let delay = Duration::from_secs((*retry_secs).max(1));
                self.pause(PauseReason::RateLimited, delay);
                return store.requeue_offline_track(track_id);
            }
            OfflineError::LowDiskSpace => {
                self.pause(PauseReason::LowDiskSpace, options.disk_retry);
                return store.requeue_offline_track(track_id);
            }
            OfflineError::Api(error) if error.kind() == ErrorKind::RateLimited => {
                let retry_secs = self.context.client.gate().cooling_down().unwrap_or(5);
                self.pause(PauseReason::RateLimited, Duration::from_secs(retry_secs));
                return store.requeue_offline_track(track_id);
            }
            OfflineError::Api(error) if error.kind() == ErrorKind::SessionExpired => {
                self.pause(PauseReason::SignedOut, super::MAX_IDLE);
                return store.requeue_offline_track(track_id);
            }
            OfflineError::Api(error) if self.is_connection_lost(track_id, error.kind()) => {
                self.pause_with_backoff(PauseReason::NoNetwork);
                return store.requeue_offline_track(track_id);
            }
            _ => {}
        }
        log::warn!("[offline] track {track_id} was not downloaded: {error}");
        if is_unavailable(error) {
            self.remove_file(report);
            let retry_at_secs = now_secs() + UNAVAILABLE_RETRY_SECS;
            let state = OfflineState::Unavailable;
            return store.fail_offline_track(track_id, state, &error.to_string(), retry_at_secs);
        }
        if matches!(error, OfflineError::Corrupted) {
            self.remove_file(report);
        }
        self.failures_in_a_row += 1;
        if self.failures_in_a_row >= FAILURES_BEFORE_PAUSE {
            self.pause_with_backoff(PauseReason::ServerErrors);
        }
        let attempts = store
            .offline_track(track_id)?
            .map_or(0, |track| track.attempts);
        let delay_secs = options
            .track_retry_secs
            .saturating_mul(1 << attempts.min(16))
            .min(MAX_TRACK_RETRY_SECS);
        store.fail_offline_track(
            track_id,
            OfflineState::Failed,
            &error.to_string(),
            now_secs() + delay_secs,
        )
    }

    fn is_connection_lost(&mut self, track_id: u64, kind: ErrorKind) -> bool {
        match kind {
            ErrorKind::Network => true,
            ErrorKind::Interrupted => {
                let count = self.interruptions.entry(track_id).or_default();
                *count += 1;
                *count < INTERRUPTIONS_BEFORE_FAILURE
            }
            _ => false,
        }
    }

    fn pause_with_backoff(&mut self, reason: PauseReason) {
        self.pause(reason, self.network_retry);
        self.network_retry = (self.network_retry * 2).min(MAX_NETWORK_RETRY);
    }

    fn remove_file(&self, report: &DownloadReport) {
        if let Some(file_id) = &report.file_id {
            self.context.directory.remove(file_id);
        }
    }

    fn remove_unknown_file(&self, report: &DownloadReport) {
        let track = self
            .context
            .collection
            .store()
            .offline_track(report.track_id);
        match track {
            Ok(Some(track)) if track.file_id == report.file_id => {}
            Ok(_) => self.remove_file(report),
            Err(e) => log::warn!("[offline] {e}"),
        }
    }
}

fn is_unavailable(error: &OfflineError) -> bool {
    match error {
        OfflineError::Protected | OfflineError::Preview | OfflineError::UnsupportedMedia => true,
        OfflineError::Api(error) => error.is_terminal_unplayable(),
        _ => false,
    }
}
