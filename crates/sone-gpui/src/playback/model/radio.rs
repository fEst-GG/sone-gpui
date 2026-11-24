use std::collections::HashSet;

use tidal_client::tidal_api::TidalTrack;

use super::checkpoint::PlayOrigin;
use super::{PendingPlay, QueueModel};

impl QueueModel {
    pub fn begin_radio(&mut self, tracks: Vec<TidalTrack>) -> Option<PendingPlay> {
        let mut played: HashSet<u64> = self.history.iter().map(|p| p.entry.track.id).collect();
        played.extend(self.current_track().map(|track| track.id));
        let mut unplayed: Vec<TidalTrack> = tracks
            .into_iter()
            .filter(|track| !played.contains(&track.id) && !self.is_skippable(track))
            .collect();
        if unplayed.is_empty() {
            return None;
        }
        let first = unplayed.remove(0);
        self.autoplay_ids = unplayed.iter().map(|track| track.id).collect();
        self.context = self.stamp_all(unplayed);
        self.uses_track_gain = true;
        let entry = self.stamp(first);
        let sources = self.sources();
        let origin = PlayOrigin::Context {
            original_index: None,
        };
        self.commit_from(entry.clone(), true, origin, sources);
        Some(PendingPlay {
            entry,
            is_chosen_by_user: false,
            has_skipped: false,
        })
    }
}
