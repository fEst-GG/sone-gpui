use super::advance::ReachabilityCheck;
use super::{QueueEntry, QueueModel, Repeat};

impl QueueModel {
    pub fn predict_next(&self, is_reachable: ReachabilityCheck) -> Option<&QueueEntry> {
        if self.repeat == Repeat::One {
            return None;
        }
        let head = self.manual.first().or_else(|| self.context.first())?;
        if !self.is_usable(&head.track, is_reachable) {
            return None;
        }
        let current_source = self.source.as_ref().map(|list| list.source.id.as_str());
        match &head.source {
            Some(tag) if Some(tag.id.as_str()) != current_source => None,
            _ => Some(head),
        }
    }

    pub fn advance_gapless(&mut self, qid: u64, track_id: u64) -> Option<QueueEntry> {
        let entry = match self.manual.iter().position(|entry| entry.qid == qid) {
            Some(index) => self.manual.remove(index),
            None => {
                let index = self
                    .context
                    .iter()
                    .position(|entry| entry.qid == qid)
                    .or_else(|| self.context.iter().position(|e| e.track.id == track_id))?;
                let entry = self.context.remove(index);
                self.drop_from_original(entry.qid);
                entry
            }
        };
        self.autoplay_ids.remove(&entry.track.id);
        self.commit_play(entry.clone(), true);
        self.clear_checkpoint();
        Some(entry)
    }
}
