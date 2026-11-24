use tidal_client::tidal_api::TidalTrack;

use super::{ContextOptions, PendingPlay, PlaybackSource, QueueModel, Random};

const MANUAL_QUEUE_KEEPING_KINDS: [&str; 2] = ["artist", "artist-tracks"];

impl QueueModel {
    pub fn play_from_source(
        &mut self,
        tracks: Vec<TidalTrack>,
        index: usize,
        source: PlaybackSource,
        random: &mut impl Random,
    ) -> Option<PendingPlay> {
        let track = tracks
            .get(index)
            .filter(|t| !self.content_prefs.blocks(t))?
            .clone();
        let candidates: Vec<TidalTrack> = tracks
            .iter()
            .filter(|candidate| !self.content_prefs.blocks(candidate))
            .cloned()
            .collect();
        let rest = match candidates
            .iter()
            .position(|candidate| candidate.id == track.id)
        {
            Some(position) => {
                let mut rest = candidates[position + 1..].to_vec();
                rest.extend_from_slice(&candidates[..position]);
                rest
            }
            None => candidates
                .into_iter()
                .filter(|c| c.id != track.id)
                .collect(),
        };
        let options = ContextOptions {
            source: Some((source, tracks)),
            ..ContextOptions::default()
        };
        self.failure_count = 0;
        if self.is_shuffled {
            self.replace_context_shuffled(rest, options, random);
        } else {
            self.replace_context(rest, options);
        }
        Some(self.begin_first(track))
    }

    pub fn play_all(
        &mut self,
        tracks: Vec<TidalTrack>,
        source: PlaybackSource,
        is_shuffled: bool,
        random: &mut impl Random,
    ) -> Option<PendingPlay> {
        let mut candidates: Vec<TidalTrack> = tracks
            .iter()
            .filter(|track| !self.is_skippable(track))
            .cloned()
            .collect();
        if candidates.is_empty() {
            return None;
        }
        self.failure_count = 0;
        let options = ContextOptions {
            clears_manual: !MANUAL_QUEUE_KEEPING_KINDS.contains(&source.kind.as_str()),
            source: Some((source, tracks)),
            ..ContextOptions::default()
        };
        let first = if is_shuffled || self.is_shuffled {
            let first = candidates.remove(random.next_below(candidates.len()));
            self.replace_context_shuffled(candidates, options, random);
            first
        } else {
            let first = candidates.remove(0);
            self.replace_context(candidates, options);
            first
        };
        Some(self.begin_first(first))
    }

    fn begin_first(&mut self, track: TidalTrack) -> PendingPlay {
        let entry = self.stamp(track);
        self.commit_play(entry.clone(), true);
        PendingPlay {
            entry,
            is_chosen_by_user: true,
            has_skipped: false,
        }
    }
}
