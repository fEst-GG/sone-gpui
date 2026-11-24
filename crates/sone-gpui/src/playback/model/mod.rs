#![allow(dead_code)]

mod advance;
mod clock;
mod edit;
mod gapless;
mod previous;
mod radio;
mod random;
mod snapshot;
mod source;
mod start;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use tidal_client::tidal_api::TidalTrack;

pub use advance::{Advance, AdvanceOptions, PendingPlay, Previous};
pub use edit::ContextOptions;
pub use random::{Random, SystemRandom};
pub use snapshot::Snapshot;
pub use source::{
    is_unavailable, is_video, ContentPrefs, Entry, PlaybackSource, PlayedTrack, SharedSource,
    SourceList,
};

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
    pub(super) current: Option<PlayedTrack>,
    pub(super) manual: Vec<Entry>,
    pub(super) context: Vec<Entry>,
    pub(super) history: Vec<PlayedTrack>,
    pub(super) original: Option<Vec<Entry>>,
    pub(super) source: Option<SharedSource>,
    pub(super) context_source: Option<SharedSource>,
    pub(super) shuffle: bool,
    pub(super) repeat: Repeat,
    pub(super) autoplay: bool,
    pub(super) use_track_gain: bool,
    pub(super) epoch: u64,
    pub(super) next_qid: u64,
    pub(super) failures: u8,
    pub(super) autoplay_ids: HashSet<u64>,
    pub(super) content: ContentPrefs,
}

impl QueueModel {
    pub fn new() -> Self {
        Self {
            use_track_gain: true,
            ..Self::default()
        }
    }

    pub fn current(&self) -> Option<&Entry> {
        self.current.as_ref().map(|played| &played.entry)
    }

    pub fn current_track(&self) -> Option<&TidalTrack> {
        self.current().map(|entry| &entry.track)
    }

    pub fn manual(&self) -> &[Entry] {
        &self.manual
    }

    pub fn context(&self) -> &[Entry] {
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
        self.shuffle
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn is_autoplay_enabled(&self) -> bool {
        self.autoplay
    }

    pub fn uses_track_gain(&self) -> bool {
        self.use_track_gain
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn len(&self) -> usize {
        self.manual.len() + self.context.len()
    }

    pub fn is_empty(&self) -> bool {
        self.manual.is_empty() && self.context.is_empty()
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
    }

    pub fn set_shuffled(&mut self, is_shuffled: bool) {
        self.shuffle = is_shuffled;
    }

    pub fn set_autoplay(&mut self, is_enabled: bool) {
        self.autoplay = is_enabled;
    }

    pub fn set_content_prefs(&mut self, content: ContentPrefs) {
        self.content = content;
    }

    pub fn reset_failures(&mut self) {
        self.failures = 0;
    }

    pub fn record_failure(&mut self) -> bool {
        self.failures += 1;
        if self.failures < MAX_CONSECUTIVE_FAILURES {
            return false;
        }
        self.failures = 0;
        true
    }

    pub fn mark_current_failed(&mut self) {
        if let Some(played) = self.current.as_mut() {
            played.has_failed = true;
        }
    }

    pub fn clear_all(&mut self) {
        *self = Self {
            shuffle: self.shuffle,
            repeat: self.repeat,
            autoplay: self.autoplay,
            content: self.content,
            use_track_gain: true,
            next_qid: self.next_qid,
            epoch: self.epoch + 1,
            ..Self::default()
        };
    }

    pub(super) fn stamp(&mut self, track: TidalTrack) -> Entry {
        self.next_qid += 1;
        Entry {
            qid: self.next_qid,
            track,
            source: None,
        }
    }

    pub(super) fn stamp_all(&mut self, tracks: Vec<TidalTrack>) -> Vec<Entry> {
        tracks.into_iter().map(|track| self.stamp(track)).collect()
    }

    pub(super) fn is_skippable(&self, track: &TidalTrack) -> bool {
        is_video(track) || is_unavailable(track, &clock::now_iso()) || self.content.blocks(track)
    }
}
