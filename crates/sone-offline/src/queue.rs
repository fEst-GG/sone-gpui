mod cleanup;
mod covers;
mod outcome;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use sone_core::{now_secs, ErrorKind};
use sone_store::{CoverKey, OfflineTrack, RemovedTrack};
use sone_sync::CollectionEvent;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::download::{CoverReport, DownloadReport, TrackDownload};
use crate::event::{OfflineEvent, PauseReason};
use crate::library::OfflineContext;
use crate::OfflineError;

const MAX_IDLE: Duration = Duration::from_secs(60 * 60);

pub struct DownloadQueue {
    context: Arc<OfflineContext>,
    collection_events: mpsc::UnboundedReceiver<CollectionEvent>,
    downloads: JoinSet<DownloadReport>,
    cover_downloads: JoinSet<CoverReport>,
    cover_tasks: HashMap<tokio::task::Id, CoverKey>,
    last_cover_event_at: Option<Instant>,
    cover_paused_until_secs: u64,
    cancel_signals: HashMap<u64, watch::Sender<bool>>,
    paused_until: Option<Instant>,
    network_retry: Duration,
    failures_in_a_row: u32,
    interruptions: HashMap<u64, u32>,
    task_track_ids: HashMap<tokio::task::Id, u64>,
}

impl DownloadQueue {
    pub(crate) fn new(
        context: Arc<OfflineContext>,
        collection_events: mpsc::UnboundedReceiver<CollectionEvent>,
    ) -> Self {
        Self {
            network_retry: context.options.network_retry,
            context,
            collection_events,
            downloads: JoinSet::new(),
            cover_downloads: JoinSet::new(),
            cover_tasks: HashMap::new(),
            last_cover_event_at: None,
            cover_paused_until_secs: 0,
            cancel_signals: HashMap::new(),
            paused_until: None,
            failures_in_a_row: 0,
            interruptions: HashMap::new(),
            task_track_ids: HashMap::new(),
        }
    }

    pub async fn run(mut self) {
        if !self.context.collection.store().is_durable() {
            log::warn!("[offline] downloads are off without the library database");
            return;
        }
        if let Err(error) = self.prepare() {
            log::error!("[offline] downloads are off: {error}");
            return;
        }
        loop {
            if let Err(error) = self.start_downloads() {
                log::warn!("[offline] {error}");
            }
            if let Err(error) = self.start_covers() {
                log::warn!("[offline] {error}");
            }
            let delay = self.next_delay();
            let context = self.context.clone();
            tokio::select! {
                event = self.collection_events.recv() => match event {
                    Some(event) => self.handle_event(event),
                    None => return,
                },
                Some(report) = self.downloads.join_next() => match report {
                    Ok(report) => self.finish_download(report),
                    Err(e) => self.recover_crashed_download(&e),
                },
                Some(report) = self.cover_downloads.join_next() => match report {
                    Ok(report) => self.finish_cover(report),
                    Err(e) => self.recover_crashed_cover(&e),
                },
                _ = context.wake_signal.notified() => {}
                _ = tokio::time::sleep(delay) => {}
            }
        }
    }

    fn prepare(&self) -> Result<(), OfflineError> {
        self.context.directory.create()?;
        self.context.covers.create()?;
        self.context
            .collection
            .store()
            .requeue_interrupted_tracks()?;
        self.reconcile();
        self.discard_missing_files()?;
        self.remove_orphans()?;
        self.discard_missing_covers()?;
        self.remove_orphan_covers()
    }

    fn next_delay(&self) -> Duration {
        let is_key_wrong = matches!(self.context.check_key(), Err(OfflineError::WrongKey));
        if is_key_wrong || self.context.account_id().is_err() {
            return MAX_IDLE;
        }
        if let Some(paused_until) = self.paused_until {
            return paused_until.saturating_duration_since(Instant::now());
        }
        let store = self.context.collection.store();
        let track_retry_at_secs = store.next_offline_retry_at_secs().ok().flatten();
        let cover_retry_at_secs = store.next_offline_cover_retry_at_secs().ok().flatten();
        let is_full = self.downloads.len() >= self.context.options.parallel_count;
        let track_retry_at_secs = track_retry_at_secs.filter(|_| !is_full);
        let cover_retry_at_secs = cover_retry_at_secs
            .filter(|_| self.cover_tasks.is_empty())
            .map(|secs| secs.max(self.cover_paused_until_secs));
        match track_retry_at_secs
            .into_iter()
            .chain(cover_retry_at_secs)
            .min()
        {
            Some(retry_at_secs) => {
                let delay = Duration::from_secs(retry_at_secs.saturating_sub(now_secs()));
                delay.clamp(Duration::from_millis(200), MAX_IDLE)
            }
            None => MAX_IDLE,
        }
    }

    fn start_downloads(&mut self) -> Result<(), OfflineError> {
        if self
            .paused_until
            .is_some_and(|until| Instant::now() < until)
        {
            return Ok(());
        }
        self.paused_until = None;
        if !self.accept_key()? {
            return Ok(());
        }
        while self.downloads.len() < self.context.options.parallel_count {
            let Ok(user_id) = self.context.account_id() else {
                return Ok(());
            };
            let store = self.context.collection.store();
            let Some(track) = store.claim_offline_track(now_secs())? else {
                if self.downloads.is_empty() {
                    self.context.set_pause(None);
                }
                return Ok(());
            };
            if self.cancel_signals.contains_key(&track.track_id) {
                return Ok(store.requeue_offline_track(track.track_id)?);
            }
            self.start_download(track, user_id);
        }
        Ok(())
    }

    fn start_download(&mut self, track: OfflineTrack, user_id: u64) {
        let (cancel, cancel_signal) = watch::channel(false);
        self.cancel_signals.insert(track.track_id, cancel);
        let download = TrackDownload {
            context: self.context.clone(),
            track,
            user_id,
            cancel_signal,
        };
        let track_id = download.track.track_id;
        let task = self.downloads.spawn(download.run());
        self.task_track_ids.insert(task.id(), track_id);
        self.context.emit(OfflineEvent::Changed);
    }

    fn handle_event(&mut self, event: CollectionEvent) {
        match event {
            CollectionEvent::Changed(_) => self.reconcile(),
            CollectionEvent::Synced => {
                let is_reachable_again = matches!(
                    self.context.pause_reason(),
                    Some(PauseReason::NoNetwork | PauseReason::SignedOut)
                );
                if is_reachable_again {
                    self.resume();
                }
                self.reconcile();
                self.context.emit(OfflineEvent::Changed);
            }
            CollectionEvent::AccountChanged => {
                for cancel in self.cancel_signals.values() {
                    cancel.send_replace(true);
                }
                self.resume();
                if let Err(error) = self.remove_orphans() {
                    log::warn!("[offline] unused files were not deleted: {error}");
                }
                self.reconcile_covers();
                self.context.emit(OfflineEvent::Changed);
            }
            CollectionEvent::SyncFailed(kind) => {
                if kind == ErrorKind::SessionExpired {
                    self.pause(PauseReason::SignedOut, MAX_IDLE);
                }
            }
        }
    }

    fn resume(&mut self) {
        self.paused_until = None;
        self.network_retry = self.context.options.network_retry;
        self.context.set_pause(None);
    }

    fn pause(&mut self, reason: PauseReason, delay: Duration) {
        let until = Instant::now() + delay;
        self.paused_until = Some(self.paused_until.map_or(until, |other| other.max(until)));
        self.context.set_pause(Some(reason));
    }

    fn accept_key(&self) -> Result<bool, OfflineError> {
        match self.context.check_key() {
            Err(OfflineError::WrongKey) => {}
            Err(error) => return Err(error),
            Ok(()) => {
                if self.context.pause_reason() == Some(PauseReason::WrongKey) {
                    self.context.set_pause(None);
                }
                return Ok(true);
            }
        }
        let store = self.context.collection.store();
        if !store.offline_collections()?.is_empty() || !store.offline_tracks()?.is_empty() {
            self.context.set_pause(Some(PauseReason::WrongKey));
            return Ok(false);
        }
        self.context.key_check.reset(&self.context.crypto, store)?;
        self.context.set_pause(None);
        Ok(true)
    }

    fn reconcile(&self) {
        match self.context.collection.reconcile_offline() {
            Ok(changes) => {
                let is_changed = !changes.is_empty();
                changes
                    .removed_tracks
                    .iter()
                    .for_each(|track| self.remove(track));
                if is_changed {
                    self.context.emit(OfflineEvent::Changed);
                }
            }
            Err(e) => log::warn!("[offline] {e}"),
        }
        self.reconcile_covers();
    }

    fn reconcile_covers(&self) {
        match self.context.collection.store().reconcile_offline_covers() {
            Ok(changes) => {
                for file_id in &changes.removed_file_ids {
                    self.context.covers.remove(file_id);
                }
                if !changes.is_empty() {
                    self.context.emit(OfflineEvent::Changed);
                }
            }
            Err(e) => log::warn!("[offline] {e}"),
        }
    }

    fn remove(&self, track: &RemovedTrack) {
        match (self.cancel_signals.get(&track.track_id), &track.file_id) {
            (Some(cancel), _) => {
                cancel.send_replace(true);
            }
            (None, Some(file_id)) => self.context.directory.remove(file_id),
            (None, None) => {}
        }
    }
}
