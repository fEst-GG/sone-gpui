use std::collections::{HashMap, HashSet, VecDeque};

use tidal_client::tidal_api::TidalTrack;

use std::sync::Arc;

use super::{QueueEntry, QueueModel, SharedSource, SourceList};

impl QueueModel {
    pub fn follow_source_order(&mut self, kind: &str, source_id: &str, order: &[TidalTrack]) {
        let source = self.context_source.as_ref().or(self.source.as_ref());
        let Some(source) = source.filter(|list| list.source.is_from(kind, source_id)) else {
            return;
        };
        let mut sorted_source = SourceList::clone(source);
        sort_by_order(&mut sorted_source.tracks, order, None);
        let sorted_source = Arc::new(sorted_source);
        let mut replace = |slot: &mut Option<SharedSource>| {
            if slot
                .as_ref()
                .is_some_and(|list| list.source.is_from(kind, source_id))
            {
                *slot = Some(Arc::clone(&sorted_source));
            }
        };
        replace(&mut self.source);
        replace(&mut self.context_source);
        let played = self.current.iter_mut().chain(self.history.iter_mut());
        for played in played {
            replace(&mut played.source);
            replace(&mut played.context_source);
        }
        if let Some(checkpoint) = self.checkpoint.as_mut() {
            checkpoint.replace_sources(&mut replace);
        }
        let upcoming_entries = match self.is_shuffled {
            true => self.original.as_mut(),
            false => Some(&mut self.context),
        };
        if let Some(upcoming_entries) = upcoming_entries {
            sort_by_order(upcoming_entries, order, Some(&self.autoplay_ids));
        }
    }
}

fn sort_by_order(
    entries: &mut [QueueEntry],
    order: &[TidalTrack],
    excluded_ids: Option<&HashSet<u64>>,
) {
    let mut positions: HashMap<u64, VecDeque<usize>> = HashMap::new();
    for (position, track) in order.iter().enumerate() {
        positions.entry(track.id).or_default().push_back(position);
    }
    let mut slots = Vec::new();
    let mut ranked_entries = Vec::new();
    for (slot, entry) in entries.iter().enumerate() {
        if excluded_ids.is_some_and(|ids| ids.contains(&entry.track.id)) {
            continue;
        }
        let position = positions
            .get_mut(&entry.track.id)
            .and_then(VecDeque::pop_front);
        if let Some(position) = position {
            slots.push(slot);
            ranked_entries.push((position, entry.clone()));
        }
    }
    ranked_entries.sort_by_key(|(position, _)| *position);
    for (slot, (_, entry)) in slots.into_iter().zip(ranked_entries) {
        entries[slot] = entry;
    }
}
