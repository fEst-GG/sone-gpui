use tidal_client::tidal_api::TidalTrack;

use super::checkpoint::{PlayOrigin, Sources};
use super::{QueueEntry, QueueModel, Random, SourceList};

#[derive(Debug, Clone, Copy, Default)]
pub struct AdvanceOptions {
    pub is_explicit: bool,
    pub is_context_first: bool,
}

#[derive(Debug, Clone)]
pub struct PendingPlay {
    #[cfg_attr(not(test), allow(dead_code))]
    pub entry: QueueEntry,
    pub is_chosen_by_user: bool,
    pub has_skipped: bool,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum AdvanceResult {
    Play(PendingPlay),
    RepeatCurrent,
    NeedsRadio,
    Ended,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum StepBackResult {
    Restart,
    Play(PendingPlay),
}

pub type ReachabilityCheck<'a> = &'a dyn Fn(&TidalTrack) -> bool;

impl QueueModel {
    pub(super) fn is_usable(&self, track: &TidalTrack, is_reachable: ReachabilityCheck) -> bool {
        !self.is_skippable(track) && is_reachable(track)
    }

    pub fn advance(
        &mut self,
        options: AdvanceOptions,
        is_reachable: ReachabilityCheck,
        random: &mut impl Random,
    ) -> AdvanceResult {
        let sources = self.sources();
        self.advance_from(options, sources, is_reachable, random)
    }

    fn advance_from(
        &mut self,
        options: AdvanceOptions,
        sources: Sources,
        is_reachable: ReachabilityCheck,
        random: &mut impl Random,
    ) -> AdvanceResult {
        if self.repeat == super::Repeat::One && !options.is_explicit && self.current.is_some() {
            return AdvanceResult::RepeatCurrent;
        }
        if options.is_explicit {
            self.failure_count = 0;
        }
        let mut has_skipped = false;
        let skips_manual = options.is_context_first
            && self
                .context
                .iter()
                .any(|entry| self.is_usable(&entry.track, is_reachable));
        while !skips_manual && !self.manual.is_empty() {
            let entry = self.manual.remove(0);
            if self.is_skippable(&entry.track) {
                has_skipped |=
                    !super::is_video(&entry.track) && !self.content_prefs.blocks(&entry.track);
                continue;
            }
            if !is_reachable(&entry.track) {
                has_skipped = true;
                continue;
            }
            if let Some(tag) = entry.source.clone() {
                if self.context_source.is_none() {
                    self.context_source = self.source.clone();
                }
                self.source = Some(std::sync::Arc::new(SourceList {
                    source: tag,
                    tracks: Vec::new(),
                }));
            }
            self.commit_from(entry.clone(), true, PlayOrigin::Manual, sources);
            return AdvanceResult::Play(PendingPlay {
                entry,
                is_chosen_by_user: options.is_explicit,
                has_skipped,
            });
        }
        if let Some(stashed) = self.context_source.take() {
            self.source = Some(stashed);
        }
        while !self.context.is_empty() {
            let entry = self.context.remove(0);
            let original_index = self.drop_from_original(entry.qid);
            let is_autoplay = self.autoplay_ids.remove(&entry.track.id);
            if self.is_skippable(&entry.track) {
                has_skipped |=
                    !super::is_video(&entry.track) && !self.content_prefs.blocks(&entry.track);
                continue;
            }
            if !is_reachable(&entry.track) {
                has_skipped = true;
                continue;
            }
            let origin = PlayOrigin::Context { original_index };
            self.commit_from(entry.clone(), true, origin, sources);
            return AdvanceResult::Play(PendingPlay {
                entry,
                is_chosen_by_user: !is_autoplay,
                has_skipped,
            });
        }
        if skips_manual && !self.manual.is_empty() {
            let explicit = AdvanceOptions {
                is_explicit: true,
                is_context_first: false,
            };
            return self.advance_from(explicit, sources, is_reachable, random);
        }
        if self.repeat == super::Repeat::All {
            return self.restart_source(sources, is_reachable, random);
        }
        if self.is_autoplay_enabled && self.track_mix_id().is_some() {
            return AdvanceResult::NeedsRadio;
        }
        AdvanceResult::Ended
    }

    fn restart_source(
        &mut self,
        sources: Sources,
        is_reachable: ReachabilityCheck,
        random: &mut impl Random,
    ) -> AdvanceResult {
        let source = self.context_source.clone().or_else(|| self.source.clone());
        let source_tracks: Vec<TidalTrack> = source
            .as_ref()
            .map(|list| list.tracks.iter().map(|e| e.track.clone()).collect())
            .unwrap_or_default();
        let has_source = !source_tracks.is_empty();
        let candidate_tracks: Vec<TidalTrack> = if has_source {
            source_tracks
        } else {
            self.history
                .iter()
                .map(|played| played.entry.track.clone())
                .chain(self.current_track().cloned())
                .collect()
        };
        let all: Vec<TidalTrack> = candidate_tracks
            .into_iter()
            .filter(|track| self.is_usable(track, is_reachable))
            .collect();
        if all.is_empty() {
            return AdvanceResult::Ended;
        }
        let entries = self.stamp_all(all);
        let mut ordered = if self.is_shuffled {
            random.shuffle(entries.clone())
        } else {
            entries.clone()
        };
        let first = ordered.remove(0);
        let original_index = entries.iter().position(|entry| entry.qid == first.qid);
        self.original = self
            .is_shuffled
            .then(|| entries.into_iter().filter(|e| e.qid != first.qid).collect());
        self.context = ordered;
        if !has_source {
            self.history.clear();
        }
        let origin = PlayOrigin::Context {
            original_index: self.is_shuffled.then_some(original_index).flatten(),
        };
        self.commit_from(first.clone(), has_source, origin, sources);
        AdvanceResult::Play(PendingPlay {
            entry: first,
            is_chosen_by_user: true,
            has_skipped: false,
        })
    }

    pub fn track_mix_id(&self) -> Option<String> {
        let mixes = self.current_track()?.mixes.as_ref()?;
        Some(mixes.get("TRACK_MIX")?.as_str()?.to_string())
    }
}
