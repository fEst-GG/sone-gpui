use super::advance::ReachabilityCheck;
use super::checkpoint::{PlayOrigin, Sources};
use super::{PendingPlay, QueueEntry, QueueModel, StepBackResult};

impl QueueModel {
    fn tagged_current(&self) -> Option<QueueEntry> {
        let mut entry = self.current.as_ref()?.entry.clone();
        entry.source = self.source.as_ref().map(|list| list.source.clone());
        Some(entry)
    }

    pub fn step_back(&mut self, is_reachable: ReachabilityCheck) -> StepBackResult {
        self.failure_count = 0;
        let sources = self.sources();
        while let Some(played) = self.history.pop() {
            if !self.is_usable(&played.entry.track, is_reachable) {
                continue;
            }
            if let Some(current) = self.tagged_current() {
                self.manual.insert(0, current);
            }
            if played.has_source {
                self.source = played.source.clone();
                self.context_source = played.context_source.clone();
            }
            let entry = played.entry.clone();
            let origin = PlayOrigin::StepBack {
                history_entry: Some(played),
            };
            self.commit_from(entry.clone(), false, origin, sources);
            return StepBackResult::Play(PendingPlay {
                entry,
                is_chosen_by_user: true,
                has_skipped: false,
            });
        }
        self.step_back_in_source(sources, is_reachable)
    }

    fn step_back_in_source(
        &mut self,
        sources: Sources,
        is_reachable: ReachabilityCheck,
    ) -> StepBackResult {
        let (Some(source), Some(current)) = (self.source.clone(), self.current()) else {
            return StepBackResult::Restart;
        };
        let current_id = current.track.id;
        let Some(index) = source.tracks.iter().position(|e| e.track.id == current_id) else {
            return StepBackResult::Restart;
        };
        let Some(previous) = source.tracks[..index]
            .iter()
            .rev()
            .find(|entry| self.is_usable(&entry.track, is_reachable))
        else {
            return StepBackResult::Restart;
        };
        let entry = self.stamp(previous.track.clone());
        if self.manual.is_empty() {
            if let Some(current) = self.current.as_ref().map(|played| played.entry.clone()) {
                self.insert_in_original_order(&current, &source.tracks);
                self.context.insert(0, current);
            }
        } else if let Some(current) = self.tagged_current() {
            self.manual.insert(0, current);
        }
        let origin = PlayOrigin::StepBack {
            history_entry: None,
        };
        self.commit_from(entry.clone(), false, origin, sources);
        StepBackResult::Play(PendingPlay {
            entry,
            is_chosen_by_user: true,
            has_skipped: false,
        })
    }

    fn insert_in_original_order(&mut self, current: &QueueEntry, source_tracks: &[QueueEntry]) {
        let Some(original) = self.original.as_mut() else {
            return;
        };
        let position_of = |id: u64| source_tracks.iter().position(|e| e.track.id == id);
        let Some(current_position) = position_of(current.track.id) else {
            original.insert(0, current.clone());
            return;
        };
        let index = original
            .iter()
            .position(|entry| position_of(entry.track.id).is_some_and(|p| p > current_position))
            .unwrap_or(original.len());
        original.insert(index, current.clone());
    }
}
