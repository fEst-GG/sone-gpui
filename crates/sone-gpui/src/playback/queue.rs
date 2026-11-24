use std::collections::HashMap;

use gpui_kit::{App, Context};
use tidal_client::tidal_api::TidalTrack;

use super::{PlaybackSource, Player};
use crate::offline::Downloads;

pub fn is_video(track: &TidalTrack) -> bool {
    track.item_type.as_deref() == Some("video")
}

pub(super) fn is_playable(track: &TidalTrack, cx: &App) -> bool {
    !is_video(track) && Downloads::global(cx).read(cx).is_playable(track.id, cx)
}

pub(super) fn next_playable_index(
    queue: &[TidalTrack],
    current: usize,
    is_playable: impl Fn(&TidalTrack) -> bool,
) -> Option<usize> {
    (current + 1..queue.len()).find(|&index| is_playable(&queue[index]))
}

pub(super) fn previous_playable_index(
    queue: &[TidalTrack],
    current: usize,
    is_playable: impl Fn(&TidalTrack) -> bool,
) -> Option<usize> {
    (0..current.min(queue.len()))
        .rev()
        .find(|&index| is_playable(&queue[index]))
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
            let first_index = self.queue.iter().position(|track| is_playable(track, cx));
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
            let mut queued_counts: HashMap<u64, usize> = HashMap::new();
            for id in &self.source_ids {
                *queued_counts.entry(*id).or_default() += 1;
            }
            let is_new = |track: &&TidalTrack| match queued_counts.get_mut(&track.id) {
                Some(count) if *count > 0 => {
                    *count -= 1;
                    false
                }
                _ => true,
            };
            tracks.iter().filter(is_new).cloned().collect()
        };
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
    use super::{is_video, next_playable_index, previous_playable_index};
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

    fn is_track(track: &TidalTrack) -> bool {
        !is_video(track)
    }

    #[test]
    fn videos_are_skipped_in_both_directions() {
        let queue = make_queue(&["track", "video", "video", "track"]);
        assert_eq!(next_playable_index(&queue, 0, is_track), Some(3));
        assert_eq!(previous_playable_index(&queue, 3, is_track), Some(0));
    }

    #[test]
    fn the_ends_of_the_queue_have_nothing_further() {
        let queue = make_queue(&["track", "video"]);
        assert_eq!(next_playable_index(&queue, 0, is_track), None);
        assert_eq!(previous_playable_index(&queue, 0, is_track), None);
    }
}
