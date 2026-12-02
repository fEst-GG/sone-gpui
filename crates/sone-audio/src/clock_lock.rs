use std::path::Path;
use std::time::{Duration, Instant};

use alsa::mixer::{Mixer, SelemChannelId, SelemId};

use crate::device_reservation::resolve_card_index;

const SYNC_STATUS_CONTROL: &str = "Sync Status";
const LOCKED_ITEM_NAME: &str = "Locked";
// After an open at a new rate the status drops only some 40 ms later; until then it still reads
// the lock from before the open.
pub(crate) const STALE_STATUS_WINDOW: Duration = Duration::from_millis(200);
pub(crate) const LOCK_TIMEOUT: Duration = Duration::from_secs(3);

pub(crate) trait ClockLockProbe: Send {
    fn is_locked(&self) -> bool;
}

pub(crate) struct SyncStatusControl {
    mixer: Mixer,
    id: SelemId,
    locked_item: u32,
}

impl SyncStatusControl {
    pub(crate) fn open(device: &str) -> Option<Self> {
        let card = resolve_card_index(device, Path::new("/proc/asound"))?;
        let mixer = Mixer::new(&format!("hw:{card}"), false).ok()?;
        let id = SelemId::new(SYNC_STATUS_CONTROL, 0);
        let locked_item = {
            let selem = mixer.find_selem(&id)?;
            let item_count = selem.get_enum_items().ok()?;
            (0..item_count).find(|&item| {
                selem
                    .get_enum_item_name(item)
                    .is_ok_and(|name| name == LOCKED_ITEM_NAME)
            })?
        };
        log::info!("[alsa-writer] {device}: waiting on {SYNC_STATUS_CONTROL} after rate changes");
        Some(Self {
            mixer,
            id,
            locked_item,
        })
    }
}

impl ClockLockProbe for SyncStatusControl {
    // Counted as locked so that an unreadable status costs at most the stale window, not the
    // whole timeout.
    fn is_locked(&self) -> bool {
        self.mixer
            .find_selem(&self.id)
            .and_then(|selem| selem.get_enum_item(SelemChannelId::mono()).ok())
            .is_none_or(|item| item == self.locked_item)
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum ResyncStatus {
    Pending,
    Locked,
    TimedOut,
}

#[derive(Default)]
pub(crate) struct ClockResync {
    has_dropped: bool,
    streaming_since: Option<Instant>,
    last_poll: Option<Instant>,
    wait_time: Duration,
}

impl ClockResync {
    pub(crate) fn update(
        &mut self,
        is_locked: bool,
        is_streaming: bool,
        now: Instant,
    ) -> ResyncStatus {
        if let Some(last_poll) = self.last_poll.replace(now) {
            self.wait_time += now.saturating_duration_since(last_poll);
        }
        if !is_streaming {
            self.streaming_since = None;
        }
        let streaming_since = is_streaming.then(|| *self.streaming_since.get_or_insert(now));
        if !is_locked {
            self.has_dropped = true;
        } else if self.has_dropped
            || streaming_since
                .is_some_and(|since| now.saturating_duration_since(since) >= STALE_STATUS_WINDOW)
        {
            return ResyncStatus::Locked;
        }
        if self.wait_time >= LOCK_TIMEOUT {
            ResyncStatus::TimedOut
        } else {
            ResyncStatus::Pending
        }
    }

    pub(crate) fn suspend(&mut self) {
        self.last_poll = None;
        self.streaming_since = None;
    }
}

pub(crate) struct ClockLockGate {
    probe: Box<dyn ClockLockProbe>,
    resync: Option<ClockResync>,
}

impl ClockLockGate {
    pub(crate) fn new(probe: Box<dyn ClockLockProbe>) -> Self {
        Self {
            probe,
            resync: Some(ClockResync::default()),
        }
    }

    pub(crate) fn arm(&mut self) {
        self.resync = Some(ClockResync::default());
    }

    pub(crate) fn cancel(&mut self) {
        self.resync = None;
    }

    pub(crate) fn wait<E>(
        &mut self,
        is_streaming: impl Fn() -> bool,
        mut on_pending: impl FnMut() -> Result<(), E>,
    ) -> Result<(), E> {
        let Some(resync) = self.resync.as_mut() else {
            return Ok(());
        };
        loop {
            match resync.update(self.probe.is_locked(), is_streaming(), Instant::now()) {
                ResyncStatus::Pending => {
                    if let Err(e) = on_pending() {
                        resync.suspend();
                        return Err(e);
                    }
                }
                ResyncStatus::Locked => {
                    log::info!(
                        "[alsa-writer] DAC clock locked after {} ms",
                        resync.wait_time.as_millis()
                    );
                    break;
                }
                ResyncStatus::TimedOut => {
                    log::warn!(
                        "[alsa-writer] DAC clock still unlocked after {} ms, writing anyway",
                        resync.wait_time.as_millis()
                    );
                    break;
                }
            }
        }
        self.resync = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
