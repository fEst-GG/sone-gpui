use super::advance::Reachable;
use super::{Entry, QueueModel, Repeat};

impl QueueModel {
    pub fn predict_next(&self, is_reachable: Reachable) -> Option<&Entry> {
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

    pub fn advance_gapless(&mut self, qid: u64, track_id: u64) -> Option<Entry> {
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
                self.autoplay_ids.remove(&track_id);
                entry
            }
        };
        self.commit_play(entry.clone(), true);
        Some(entry)
    }
}
