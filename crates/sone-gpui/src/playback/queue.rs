use std::collections::HashSet;

use gpui_kit::Context;
use tidal_client::tidal_api::TidalTrack;

use super::{PlaybackSource, Player};

pub fn is_video(track: &TidalTrack) -> bool {
    track.item_type.as_deref() == Some("video")
}

pub fn next_playable_index(queue: &[TidalTrack], current: usize) -> Option<usize> {
    (current + 1..queue.len()).find(|&index| !is_video(&queue[index]))
}

pub fn previous_playable_index(queue: &[TidalTrack], current: usize) -> Option<usize> {
    (0..current.min(queue.len()))
        .rev()
        .find(|&index| !is_video(&queue[index]))
}

impl Player {
    #[cfg(test)]
    pub fn queue_len(&self) -> usize {
        self.queue.len()
    }

    pub fn play_queue(
        &mut self,
        queue: Vec<TidalTrack>,
        index: usize,
        source: PlaybackSource,
        cx: &mut Context<Self>,
    ) {
        self.source_ids = queue.iter().map(|track| track.id).collect();
        self.tail_count = 0;
        self.queue = queue;
        self.source = Some(source);
        self.play_index(index, cx);
    }

    pub fn insert_next(&mut self, tracks: Vec<TidalTrack>, cx: &mut Context<Self>) {
        let Some(current_index) = self.current_index else {
            self.add_to_queue(tracks, cx);
            return;
        };
        let position = current_index + 1;
        let tail_start = self.queue.len() - self.tail_count;
        if position > tail_start {
            self.tail_count += tracks.len();
        }
        self.queue.splice(position..position, tracks);
        cx.notify();
    }

    pub fn add_to_queue(&mut self, tracks: Vec<TidalTrack>, cx: &mut Context<Self>) {
        self.tail_count += tracks.len();
        self.queue.extend(tracks);
        if self.current_index.is_none() {
            let first_index = self.queue.iter().position(|track| !is_video(track));
            if let Some(index) = first_index {
                self.play_index(index, cx);
            }
        }
        cx.notify();
    }

    pub fn extend_source(&mut self, source_id: &str, tracks: &[TidalTrack]) {
        let is_same_source = self
            .source
            .as_ref()
            .is_some_and(|source| source.id == source_id);
        if !is_same_source {
            return;
        }
        let has_queued_prefix = tracks.len() >= self.source_ids.len()
            && tracks
                .iter()
                .zip(&self.source_ids)
                .all(|(track, id)| track.id == *id);
        let new_tracks: Vec<TidalTrack> = if has_queued_prefix {
            tracks[self.source_ids.len()..].to_vec()
        } else {
            let queued_ids: HashSet<u64> = self.source_ids.iter().copied().collect();
            let is_new = |track: &&TidalTrack| !queued_ids.contains(&track.id);
            tracks.iter().filter(is_new).cloned().collect()
        };
        self.splice_into_source(new_tracks);
    }

    pub fn source_track_count(&self, source_id: &str) -> Option<usize> {
        let is_same_source = self
            .source
            .as_ref()
            .is_some_and(|source| source.id == source_id);
        is_same_source.then_some(self.source_ids.len())
    }

    pub fn append_to_source(
        &mut self,
        source_id: &str,
        queued_count: usize,
        tracks: Vec<TidalTrack>,
    ) -> bool {
        let can_append = self.source_track_count(source_id) == Some(queued_count);
        if can_append {
            self.splice_into_source(tracks);
        }
        can_append
    }

    fn splice_into_source(&mut self, new_tracks: Vec<TidalTrack>) {
        let tail_start = self.queue.len() - self.tail_count;
        if let Some(index) = self.current_index.as_mut() {
            if *index >= tail_start {
                *index += new_tracks.len();
            }
        }
        self.source_ids
            .extend(new_tracks.iter().map(|track| track.id));
        self.queue.splice(tail_start..tail_start, new_tracks);
    }
}

#[cfg(test)]
mod tests {
    use super::{next_playable_index, previous_playable_index};
    use tidal_client::tidal_api::TidalTrack;

    fn make_queue(item_types: &[&str]) -> Vec<TidalTrack> {
        item_types
            .iter()
            .enumerate()
            .map(|(index, item_type)| {
                serde_json::from_value(serde_json::json!({
                    "id": index,
                    "title": "Item",
                    "duration": 1,
                    "itemType": item_type,
                }))
                .unwrap()
            })
            .collect()
    }

    #[test]
    fn videos_are_skipped_in_both_directions() {
        let queue = make_queue(&["track", "video", "video", "track"]);
        assert_eq!(next_playable_index(&queue, 0), Some(3));
        assert_eq!(previous_playable_index(&queue, 3), Some(0));
    }

    #[test]
    fn the_ends_of_the_queue_have_nothing_further() {
        let queue = make_queue(&["track", "video"]);
        assert_eq!(next_playable_index(&queue, 0), None);
        assert_eq!(previous_playable_index(&queue, 0), None);
    }
}
