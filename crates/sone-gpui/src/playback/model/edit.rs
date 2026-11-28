use std::collections::HashMap;
use std::sync::Arc;

use tidal_client::tidal_api::TidalTrack;

use super::{PendingPlay, PlaybackSource, QueueEntry, QueueModel, Random, SourceList};

#[derive(Default)]
pub struct ContextOptions {
    pub is_album: bool,
    pub clears_manual: bool,
    pub source: Option<(PlaybackSource, Vec<TidalTrack>)>,
}

impl QueueModel {
    fn begin_context(
        &mut self,
        tracks: Vec<TidalTrack>,
        options: ContextOptions,
    ) -> Vec<QueueEntry> {
        let candidates: Vec<TidalTrack> = tracks
            .into_iter()
            .filter(|track| !self.content_prefs.blocks(track))
            .collect();
        self.uses_track_gain = !options.is_album;
        if options.clears_manual {
            self.manual.clear();
        }
        self.context_source = None;
        self.autoplay_ids.clear();
        self.source = options.source.map(|(source, tracks)| {
            let tracks = self.stamp_all(tracks);
            Arc::new(SourceList { source, tracks })
        });
        self.stamp_all(candidates)
    }

    pub fn replace_context(&mut self, tracks: Vec<TidalTrack>, options: ContextOptions) {
        let entries = self.begin_context(tracks, options);
        self.original = None;
        self.context = entries;
    }

    pub fn replace_context_shuffled(
        &mut self,
        tracks: Vec<TidalTrack>,
        options: ContextOptions,
        random: &mut impl Random,
    ) {
        let entries = self.begin_context(tracks, options);
        self.original = self.is_shuffled.then(|| entries.clone());
        self.context = random.shuffle(entries);
    }

    pub fn add_to_queue(&mut self, tracks: Vec<TidalTrack>, source: Option<PlaybackSource>) {
        let entries = self.make_manual_entries(tracks, source);
        self.manual.extend(entries);
    }

    pub fn play_next_in_queue(
        &mut self,
        tracks: Vec<TidalTrack>,
        source: Option<PlaybackSource>,
        held_qid: Option<u64>,
    ) {
        let entries = self.make_manual_entries(tracks, source);
        let index = match self.manual.first() {
            Some(first) if Some(first.qid) == held_qid => 1,
            _ => 0,
        };
        self.manual.splice(index..index, entries);
    }

    fn make_manual_entries(
        &mut self,
        tracks: Vec<TidalTrack>,
        source: Option<PlaybackSource>,
    ) -> Vec<QueueEntry> {
        let candidates: Vec<TidalTrack> = tracks
            .into_iter()
            .filter(|track| !self.content_prefs.blocks(track))
            .collect();
        let mut entries = self.stamp_all(candidates);
        for entry in &mut entries {
            entry.source = source.clone();
        }
        entries
    }

    pub fn append_to_context(&mut self, tracks: Vec<TidalTrack>, random: &mut impl Random) {
        let entries: Vec<QueueEntry> = {
            let candidates: Vec<TidalTrack> = tracks
                .into_iter()
                .filter(|track| !self.content_prefs.blocks(track))
                .collect();
            self.stamp_all(candidates)
        };
        if entries.is_empty() {
            return;
        }
        if self.is_shuffled {
            if let Some(original) = self.original.as_mut() {
                original.extend(entries.iter().cloned());
            }
            for entry in entries {
                let index = match self.context.len() {
                    0 => 0,
                    len => 1 + random.next_below(len),
                };
                self.context.insert(index, entry);
            }
        } else {
            self.context.extend(entries);
        }
    }

    pub fn extend_source(
        &mut self,
        kind: &str,
        source_id: &str,
        tracks: &[TidalTrack],
        random: &mut impl Random,
    ) {
        let source = self.source.as_ref();
        let Some(source) = source.filter(|list| list.source.is_from(kind, source_id)) else {
            return;
        };
        let known: Vec<u64> = source.tracks.iter().map(|entry| entry.track.id).collect();
        let has_known_prefix = tracks.len() >= known.len()
            && tracks.iter().zip(&known).all(|(track, id)| track.id == *id);
        let new_tracks: Vec<TidalTrack> = if has_known_prefix {
            tracks[known.len()..].to_vec()
        } else {
            let mut counts: HashMap<u64, usize> = HashMap::new();
            for id in &known {
                *counts.entry(*id).or_default() += 1;
            }
            tracks
                .iter()
                .filter(|track| match counts.get_mut(&track.id) {
                    Some(count) if *count > 0 => {
                        *count -= 1;
                        false
                    }
                    _ => true,
                })
                .cloned()
                .collect()
        };
        if new_tracks.is_empty() {
            return;
        }
        let stamped = self.stamp_all(new_tracks.clone());
        if let Some(source) = self.source.as_mut() {
            Arc::make_mut(source).tracks.extend(stamped);
        }
        self.append_to_context(new_tracks, random);
    }

    pub fn source_track_count(&self, kind: &str, source_id: &str) -> Option<usize> {
        let source = self.source.as_ref()?;
        let is_same_source = source.source.is_from(kind, source_id);
        is_same_source.then_some(source.tracks.len())
    }

    pub fn append_to_source(
        &mut self,
        kind: &str,
        source_id: &str,
        queued_count: usize,
        tracks: Vec<TidalTrack>,
        random: &mut impl Random,
    ) -> bool {
        if self.source_track_count(kind, source_id) != Some(queued_count) {
            return false;
        }
        let queued = self.source.iter().flat_map(|source| source.tracks.iter());
        let mut all_tracks: Vec<TidalTrack> = queued.map(|entry| entry.track.clone()).collect();
        all_tracks.extend(tracks);
        self.extend_source(kind, source_id, &all_tracks, random);
        true
    }

    pub fn remove_at(&mut self, index: usize) {
        if index < self.manual.len() {
            self.manual.remove(index);
            return;
        }
        let context_index = index - self.manual.len();
        if context_index >= self.context.len() {
            return;
        }
        let removed = self.context.remove(context_index);
        if let Some(original) = self.original.as_mut() {
            original.retain(|entry| entry.qid != removed.qid);
        }
    }

    pub fn play_at(&mut self, index: usize) -> Option<PendingPlay> {
        let track = if index < self.manual.len() {
            &self.manual[index].track
        } else {
            &self.context.get(index - self.manual.len())?.track
        };
        if self.is_skippable(track) {
            return None;
        }
        let entry = if index < self.manual.len() {
            self.manual.remove(index)
        } else {
            let entry = self.context.remove(index - self.manual.len());
            self.drop_from_original(entry.qid);
            entry
        };
        self.failure_count = 0;
        self.autoplay_ids.remove(&entry.track.id);
        self.commit_play(entry.clone(), true);
        Some(PendingPlay {
            entry,
            is_chosen_by_user: true,
            has_skipped: false,
        })
    }

    pub fn adopt(&mut self, track: TidalTrack) -> QueueEntry {
        let entry = self.stamp(track);
        self.commit_play(entry.clone(), true);
        entry
    }

    pub fn reorder(&mut self, order: &[u64], manual_count: usize) {
        let mut pool: HashMap<u64, QueueEntry> = self
            .manual
            .drain(..)
            .chain(self.context.drain(..))
            .map(|entry| (entry.qid, entry))
            .collect();
        let entries: Vec<QueueEntry> = order.iter().filter_map(|qid| pool.remove(qid)).collect();
        let split = manual_count.min(entries.len());
        self.context = entries[split..].to_vec();
        self.manual = entries[..split].to_vec();
    }

    pub fn clear_queue(&mut self) {
        self.manual.clear();
        self.context.clear();
        self.original = None;
        self.source = None;
        self.context_source = None;
        self.autoplay_ids.clear();
    }

    pub fn toggle_shuffle(&mut self, random: &mut impl Random) {
        if self.is_shuffled {
            if let Some(original) = self.original.take() {
                let present: std::collections::HashSet<u64> =
                    self.context.iter().map(|entry| entry.qid).collect();
                self.context = original
                    .into_iter()
                    .filter(|entry| present.contains(&entry.qid))
                    .collect();
            }
            self.is_shuffled = false;
            return;
        }
        self.original = Some(self.context.clone());
        self.context = random.shuffle(std::mem::take(&mut self.context));
        self.is_shuffled = true;
    }

    pub(super) fn drop_from_original(&mut self, qid: u64) -> Option<usize> {
        let original = self.original.as_mut()?;
        let index = original.iter().position(|entry| entry.qid == qid)?;
        original.retain(|entry| entry.qid != qid);
        Some(index)
    }
}
