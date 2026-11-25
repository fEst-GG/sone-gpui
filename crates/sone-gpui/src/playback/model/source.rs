use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tidal_client::tidal_api::TidalTrack;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackSource {
    pub kind: String,
    pub id: String,
    pub name: String,
}

impl PlaybackSource {
    pub fn is_from(&self, kind: &str, id: &str) -> bool {
        self.kind == kind && self.id == id
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueEntry {
    pub qid: u64,
    pub track: TidalTrack,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<PlaybackSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceList {
    pub source: PlaybackSource,
    pub tracks: Vec<QueueEntry>,
}

pub type SharedSource = Arc<SourceList>;

#[derive(Debug, Clone)]
pub struct PlayedTrack {
    pub entry: QueueEntry,
    pub source: Option<SharedSource>,
    pub context_source: Option<SharedSource>,
    pub has_failed: bool,
    pub has_source: bool,
}

pub fn is_video(track: &TidalTrack) -> bool {
    track.item_type.as_deref() == Some("video")
}

pub fn is_unavailable(track: &TidalTrack, now: &str) -> bool {
    if is_video(track) {
        return false;
    }
    if track.stream_ready == Some(false) || track.allow_streaming == Some(false) {
        return true;
    }
    let start = track.stream_start_date.as_deref().unwrap_or_default();
    start.len() >= 19 && start[..19] > *now
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentPrefs {
    pub allow_explicit: bool,
    pub allow_ai: bool,
}

impl Default for ContentPrefs {
    fn default() -> Self {
        Self {
            allow_explicit: true,
            allow_ai: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockReason {
    Ai,
    Explicit,
}

impl BlockReason {
    pub fn message(self) -> &'static str {
        match self {
            Self::Ai => "AI content is turned off in Settings",
            Self::Explicit => "Explicit content is turned off in Settings",
        }
    }
}

impl ContentPrefs {
    pub fn block_reason_for_flags(
        &self,
        is_explicit: Option<bool>,
        is_ai: Option<bool>,
    ) -> Option<BlockReason> {
        if !self.allow_ai && is_ai == Some(true) {
            return Some(BlockReason::Ai);
        }
        (!self.allow_explicit && is_explicit == Some(true)).then_some(BlockReason::Explicit)
    }

    pub fn block_reason(&self, track: &TidalTrack) -> Option<BlockReason> {
        self.block_reason_for_flags(track.explicit, track.ai)
    }

    pub fn blocks(&self, track: &TidalTrack) -> bool {
        self.block_reason(track).is_some()
    }
}
