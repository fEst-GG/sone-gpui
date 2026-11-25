use std::collections::{HashMap, HashSet};

use sone_core::now_secs;
use sone_store::{OfflineCollection, OfflineState};

use crate::{OfflineError, OfflineLibrary, PauseReason};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackStatus {
    pub state: OfflineState,
    pub error: Option<String>,
    pub is_cover_missing: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OfflineSnapshot {
    pub collections: HashSet<OfflineCollection>,
    pub tracks: HashMap<u64, TrackStatus>,
    pub collections_without_cover: HashSet<OfflineCollection>,
    pub used_bytes: u64,
    pub pause_reason: Option<PauseReason>,
    pub access_period: (u64, u64),
}

impl OfflineSnapshot {
    pub fn is_expired(&self) -> bool {
        let (from_secs, until_secs) = self.access_period;
        !(from_secs..=until_secs).contains(&now_secs())
    }
}

impl OfflineLibrary {
    pub fn snapshot(&self) -> Result<OfflineSnapshot, OfflineError> {
        let store = self.collection().store();
        let tracks = store.offline_tracks()?;
        let gaps = store.offline_cover_gaps()?;
        Ok(OfflineSnapshot {
            collections: store.offline_collections()?.into_iter().collect(),
            collections_without_cover: gaps.collections,
            used_bytes: tracks.iter().map(|track| track.media.size_bytes).sum(),
            tracks: tracks
                .into_iter()
                .map(|track| {
                    let cover_error = gaps.track_errors.get(&track.track_id);
                    let status = TrackStatus {
                        state: track.state,
                        error: track.error.or_else(|| cover_error.cloned().flatten()),
                        is_cover_missing: cover_error.is_some(),
                    };
                    (track.track_id, status)
                })
                .collect(),
            pause_reason: self.pause_reason(),
            access_period: self.access_period()?,
        })
    }
}
