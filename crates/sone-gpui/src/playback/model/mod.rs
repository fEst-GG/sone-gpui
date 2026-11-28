mod advance;
mod checkpoint;
mod clock;
mod edit;
mod gapless;
mod previous;
mod radio;
mod random;
mod resort;
#[cfg(test)]
mod resort_tests;
#[cfg(test)]
mod rollback_tests;
mod snapshot;
mod source;
mod start;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use tidal_client::tidal_api::TidalTrack;

pub use advance::{AdvanceOptions, AdvanceResult, PendingPlay, StepBackResult};
pub use checkpoint::Rollback;
pub use edit::ContextOptions;
pub use random::{Random, SystemRandom};
pub use snapshot::QueueSnapshot;
pub use source::{
    is_unavailable, is_video, BlockReason, ContentPrefs, PlaybackSource, PlayedTrack, QueueEntry,
    SharedSource, SourceList,
};

pub fn is_unavailable_now(track: &TidalTrack) -> bool {
    is_unavailable(track, &clock::now_iso())
}

pub const MAX_HISTORY: usize = 500;
pub const MAX_CONSECUTIVE_FAILURES: u8 = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    pub fn to_index(self) -> u8 {
        self as u8
    }

    pub fn from_index(index: u64) -> Self {
        match index {
            1 => Self::All,
            2 => Self::One,
            _ => Self::Off,
        }
    }
}

#[derive(Default)]
pub struct QueueModel {
    pub(super) autoplay_ids: HashSet<u64>,
    pub(super) current: Option<PlayedTrack>,
    pub(super) manual: Vec<QueueEntry>,
    pub(super) context: Vec<QueueEntry>,
    pub(super) history: Vec<PlayedTrack>,
    pub(super) original: Option<Vec<QueueEntry>>,
    pub(super) source: Option<SharedSource>,
    pub(super) context_source: Option<SharedSource>,
    pub(super) is_shuffled: bool,
    pub(super) repeat: Repeat,
    pub(super) is_autoplay_enabled: bool,
    pub(super) uses_track_gain: bool,
    pub(super) next_qid: u64,
    pub(super) failure_count: u8,
    checkpoint: Option<checkpoint::PlayCheckpoint>,
    pub(super) content_prefs: ContentPrefs,
}

impl QueueModel {
    pub fn new() -> Self {
        Self {
            uses_track_gain: true,
            ..Self::default()
        }
    }

    pub fn current(&self) -> Option<&QueueEntry> {
        self.current.as_ref().map(|played| &played.entry)
    }

    pub fn current_track(&self) -> Option<&TidalTrack> {
        self.current().map(|entry| &entry.track)
    }

    pub fn manual(&self) -> &[QueueEntry] {
        &self.manual
    }

    pub fn context(&self) -> &[QueueEntry] {
        &self.context
    }

    pub fn history(&self) -> &[PlayedTrack] {
        &self.history
    }

    pub fn source(&self) -> Option<&SourceList> {
        self.source.as_deref()
    }

    pub fn context_source(&self) -> Option<&SourceList> {
        self.context_source.as_deref()
    }

    pub fn is_shuffled(&self) -> bool {
        self.is_shuffled
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn is_autoplay_enabled(&self) -> bool {
        self.is_autoplay_enabled
    }

    pub fn uses_track_gain(&self) -> bool {
        self.uses_track_gain
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
    }

    pub fn set_shuffled(&mut self, is_shuffled: bool) {
        self.is_shuffled = is_shuffled;
    }

    pub fn set_autoplay(&mut self, is_enabled: bool) {
        self.is_autoplay_enabled = is_enabled;
    }

    pub fn content_prefs(&self) -> ContentPrefs {
        self.content_prefs
    }

    pub fn set_content_prefs(&mut self, content_prefs: ContentPrefs) {
        self.content_prefs = content_prefs;
    }

    pub fn record_failure(&mut self) -> bool {
        self.failure_count += 1;
        if self.failure_count < MAX_CONSECUTIVE_FAILURES {
            return false;
        }
        self.failure_count = 0;
        true
    }

    pub fn mark_current_failed(&mut self) {
        if let Some(played) = self.current.as_mut() {
            played.has_failed = true;
        }
    }

    pub fn clear_all(&mut self) {
        *self = Self {
            is_shuffled: self.is_shuffled,
            repeat: self.repeat,
            is_autoplay_enabled: self.is_autoplay_enabled,
            content_prefs: self.content_prefs,
            uses_track_gain: true,
            next_qid: self.next_qid,
            ..Self::default()
        };
    }

    pub(super) fn stamp(&mut self, track: TidalTrack) -> QueueEntry {
        self.next_qid += 1;
        QueueEntry {
            qid: self.next_qid,
            track,
            source: None,
        }
    }

    pub(super) fn stamp_all(&mut self, tracks: Vec<TidalTrack>) -> Vec<QueueEntry> {
        tracks.into_iter().map(|track| self.stamp(track)).collect()
    }

    pub(super) fn is_skippable(&self, track: &TidalTrack) -> bool {
        is_video(track)
            || is_unavailable(track, &clock::now_iso())
            || self.content_prefs.blocks(track)
    }
}
