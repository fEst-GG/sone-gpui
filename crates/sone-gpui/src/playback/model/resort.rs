use std::collections::{HashMap, HashSet, VecDeque};

use tidal_client::tidal_api::TidalTrack;

use super::{QueueEntry, QueueModel};

impl QueueModel {
    pub fn follow_source_order(&mut self, kind: &str, source_id: &str, order: &[TidalTrack]) {
        let source = self.context_source.as_mut().or(self.source.as_mut());
        let Some(source) = source.filter(|list| list.source.is_from(kind, source_id)) else {
            return;
        };
        sort_by_order(&mut std::sync::Arc::make_mut(source).tracks, order, None);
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
