use super::advance::Reachable;
use super::{Entry, PendingPlay, Previous, QueueModel};

impl QueueModel {
    fn take_tagged_current(&mut self) -> Option<Entry> {
        let mut entry = self.current.take()?.entry;
        entry.source = self.source.as_ref().map(|list| list.source.clone());
        Some(entry)
    }

    pub fn step_back(&mut self, is_reachable: Reachable) -> Previous {
        self.failures = 0;
        while let Some(played) = self.history.pop() {
            if !self.is_usable(&played.entry.track, is_reachable) {
                continue;
            }
            if let Some(current) = self.take_tagged_current() {
                self.manual.insert(0, current);
            }
            if played.is_stamped {
                self.source = played.playing_from;
                self.context_source = played.context_from;
            }
            let entry = played.entry;
            self.commit_play(entry.clone(), false);
            return Previous::Play(PendingPlay {
                entry,
                is_chosen_by_user: true,
                has_skipped: false,
            });
        }
        self.step_back_in_source(is_reachable)
    }

    fn step_back_in_source(&mut self, is_reachable: Reachable) -> Previous {
        let (Some(source), Some(current)) = (self.source.clone(), self.current()) else {
            return Previous::Restart;
        };
        let current_id = current.track.id;
        let Some(index) = source.tracks.iter().position(|e| e.track.id == current_id) else {
            return Previous::Restart;
        };
        let Some(previous) = source.tracks[..index]
            .iter()
            .rev()
            .find(|entry| self.is_usable(&entry.track, is_reachable))
        else {
            return Previous::Restart;
        };
        let entry = self.stamp(previous.track.clone());
        if self.manual.is_empty() {
            if let Some(current) = self.current.as_ref().map(|played| played.entry.clone()) {
                self.insert_in_original_order(&current, &source.tracks);
                self.context.insert(0, current);
            }
        } else if let Some(current) = self.take_tagged_current() {
            self.manual.insert(0, current);
        }
        self.commit_play(entry.clone(), false);
        Previous::Play(PendingPlay {
            entry,
            is_chosen_by_user: true,
            has_skipped: false,
        })
    }

    fn insert_in_original_order(&mut self, current: &Entry, source_tracks: &[Entry]) {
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
