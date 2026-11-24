use std::collections::{HashMap, HashSet};

use sone_core::now_secs;
use sone_store::{OfflineCollection, OfflineState};

use crate::{OfflineError, OfflineLibrary, PauseReason};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackStatus {
    pub state: OfflineState,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OfflineSnapshot {
    pub collections: HashSet<OfflineCollection>,
    pub tracks: HashMap<u64, TrackStatus>,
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
        Ok(OfflineSnapshot {
            collections: store.offline_collections()?.into_iter().collect(),
            used_bytes: tracks.iter().map(|track| track.media.size_bytes).sum(),
            tracks: tracks
                .into_iter()
                .map(|track| {
                    let status = TrackStatus {
                        state: track.state,
                        error: track.error,
                    };
                    (track.track_id, status)
                })
                .collect(),
            pause_reason: self.pause_reason(),
            access_period: self.access_period()?,
        })
    }
}
