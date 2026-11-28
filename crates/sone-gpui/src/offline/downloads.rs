use std::collections::HashMap;

use gpui_kit::*;
use sone_core::ErrorKind;
use sone_offline::{OfflineEvent, OfflineLibrary, OfflineSnapshot, PauseReason, TrackStatus};
use sone_store::{OfflineCollection, OfflineState};
use sone_sync::CollectionError;

use crate::backend::AppState;
use crate::collection::Library;
use crate::lyrics::sync_offline_lyrics;
use crate::offline_device::OfflineDevice;

struct GlobalDownloads(Entity<Downloads>);

impl Global for GlobalDownloads {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackDownload {
    Queued,
    Downloading { percent: u8 },
    Ready,
    Failed { error: String },
    Unavailable { error: String },
}

pub struct Downloads {
    library: OfflineLibrary,
    snapshot: OfflineSnapshot,
    progress: HashMap<u64, u8>,
    is_stale: bool,
    _snapshot_task: Option<Task<()>>,
    _event_task: Option<Task<()>>,
    _library_observation: Subscription,
}

impl Downloads {
    pub fn init(cx: &mut App) {
        let state = AppState::global(cx);
        let library = state.offline.clone();
        let events = state.take_offline_events();
        let downloads = cx.new(|cx| {
            let event_task = events.map(|mut events| {
                cx.spawn(async move |this, cx| {
                    while let Some(event) = events.recv().await {
                        let is_alive = this
                            .update(cx, |this: &mut Self, cx| this.handle_event(event, cx))
                            .is_ok();
                        if !is_alive {
                            break;
                        }
                    }
                })
            });
            let mut downloads = Self {
                library,
                snapshot: OfflineSnapshot::default(),
                progress: HashMap::new(),
                is_stale: false,
                _snapshot_task: None,
                _event_task: event_task,
                _library_observation: cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
            };
            downloads.reload(cx);
            downloads
        });
        cx.set_global(GlobalDownloads(downloads));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalDownloads>().0.clone()
    }

    pub fn try_global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalDownloads>()
            .map(|global| global.0.clone())
    }

    pub(super) fn handle_event(&mut self, event: OfflineEvent, cx: &mut Context<Self>) {
        match event {
            OfflineEvent::Changed => {
                self.reload(cx);
                sync_offline_lyrics(cx);
            }
            OfflineEvent::Progress { track_id, percent } => {
                self.progress.insert(track_id, percent);
                cx.notify();
            }
        }
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.is_stale = true;
        if self._snapshot_task.is_some() {
            return;
        }
        self._snapshot_task = Some(cx.spawn(async move |this, cx| {
            while let Ok(Some(library)) = this.update(cx, |this, _| this.begin_read()) {
                let read_task = cx
                    .background_executor()
                    .spawn(async move { library.snapshot() });
                let result = read_task.await;
                this.update(cx, |this, cx| match result {
                    Ok(snapshot) => this.replace_snapshot(snapshot, cx),
                    Err(e) => log::warn!("[offline] {e}"),
                })
                .ok();
            }
            this.update(cx, |this, _| this._snapshot_task = None).ok();
        }));
    }

    fn begin_read(&mut self) -> Option<OfflineLibrary> {
        std::mem::take(&mut self.is_stale).then(|| self.library.clone())
    }

    fn replace_snapshot(&mut self, snapshot: OfflineSnapshot, cx: &mut Context<Self>) {
        self.progress.retain(|track_id, _| {
            let status = snapshot.tracks.get(track_id);
            status.is_some_and(|status| status.state == OfflineState::Downloading)
        });
        self.snapshot = snapshot;
        cx.notify();
    }

    pub fn track(&self, track_id: u64) -> Option<TrackDownload> {
        let status = self.snapshot.tracks.get(&track_id)?;
        let error = status.error.clone().unwrap_or_default();
        Some(match describe_state(status) {
            OfflineState::Queued => TrackDownload::Queued,
            OfflineState::Downloading => TrackDownload::Downloading {
                percent: match status.state {
                    OfflineState::Ready => 100,
                    _ => self.progress.get(&track_id).copied().unwrap_or_default(),
                },
            },
            OfflineState::Ready => TrackDownload::Ready,
            OfflineState::Failed => TrackDownload::Failed { error },
            OfflineState::Unavailable => TrackDownload::Unavailable { error },
        })
    }

    pub fn is_ready(&self, track_id: u64) -> bool {
        let status = self.snapshot.tracks.get(&track_id);
        status.is_some_and(|status| status.state == OfflineState::Ready)
    }

    pub fn is_cover_missing(&self, collection: &OfflineCollection) -> bool {
        self.snapshot.collections_without_cover.contains(collection)
    }

    pub fn is_playable(&self, track_id: u64, cx: &App) -> bool {
        let is_unreachable = Library::global(cx).read(cx).is_unreachable();
        !is_unreachable || (self.is_ready(track_id) && !self.snapshot.is_expired())
    }

    pub fn is_enabled(&self, collection: &OfflineCollection) -> bool {
        self.snapshot.collections.contains(collection)
    }

    pub fn is_empty(&self) -> bool {
        self.snapshot.collections.is_empty() && self.snapshot.tracks.is_empty()
    }

    pub fn is_expired(&self) -> bool {
        self.snapshot.is_expired()
    }

    pub fn used_bytes(&self) -> u64 {
        self.snapshot.used_bytes
    }

    pub fn pause_reason(&self) -> Option<PauseReason> {
        self.snapshot.pause_reason
    }

    pub fn count(&self, state: OfflineState) -> usize {
        let tracks = self.snapshot.tracks.values();
        tracks
            .filter(|track| describe_state(track) == state)
            .count()
    }

    pub fn set_enabled(
        &mut self,
        collection: OfflineCollection,
        is_enabled: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), ErrorKind>> {
        if is_enabled {
            OfflineDevice::register(cx);
        }
        self.run_edit(
            move |library| {
                let sync = library.collection();
                match is_enabled {
                    true => sync.enable_offline(&collection),
                    false => sync.disable_offline(&collection),
                }
            },
            cx,
        )
    }

    pub fn remove_all(&mut self, cx: &mut Context<Self>) -> Task<Result<(), ErrorKind>> {
        self.run_edit(|library| library.collection().disable_all_offline(), cx)
    }

    fn run_edit(
        &mut self,
        edit: impl FnOnce(&OfflineLibrary) -> Result<(), CollectionError> + Send + 'static,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), ErrorKind>> {
        let library = self.library.clone();
        let edit_task = cx
            .background_executor()
            .spawn(async move { edit(&library) });
        cx.spawn(async move |this, cx| {
            let result = edit_task.await;
            this.update(cx, |this, cx| this.reload(cx)).ok();
            result.map_err(|error| {
                log::warn!("[offline] {error}");
                error.kind()
            })
        })
    }
}

fn describe_state(status: &TrackStatus) -> OfflineState {
    match (status.state, status.is_cover_missing) {
        (OfflineState::Ready, true) => OfflineState::Downloading,
        (state, _) => state,
    }
}

#[cfg(test)]
mod tests {
    use sone_offline::TrackStatus;
    use sone_store::OfflineState;

    use super::describe_state;

    fn make_status(
        state: OfflineState,
        is_cover_missing: bool,
        error: Option<&str>,
    ) -> TrackStatus {
        TrackStatus {
            state,
            error: error.map(str::to_string),
            is_cover_missing,
        }
    }

    #[test]
    fn a_finished_track_never_fails_because_of_its_cover() {
        let cases = [
            (
                make_status(OfflineState::Ready, true, Some("500")),
                OfflineState::Downloading,
            ),
            (
                make_status(OfflineState::Ready, true, None),
                OfflineState::Downloading,
            ),
            (
                make_status(OfflineState::Ready, false, None),
                OfflineState::Ready,
            ),
            (
                make_status(OfflineState::Failed, true, Some("503")),
                OfflineState::Failed,
            ),
            (
                make_status(OfflineState::Unavailable, true, None),
                OfflineState::Unavailable,
            ),
        ];
        for (status, expected) in cases {
            assert_eq!(describe_state(&status), expected, "{status:?}");
        }
    }
}
