use tidal_client::tidal_api::TidalTrack;

use super::{Entry, PlayedTrack, QueueModel, Random, SourceList, MAX_HISTORY};

#[derive(Debug, Clone, Copy, Default)]
pub struct AdvanceOptions {
    pub is_explicit: bool,
    pub is_context_first: bool,
}

#[derive(Debug, Clone)]
pub struct PendingPlay {
    pub entry: Entry,
    pub is_chosen_by_user: bool,
    pub has_skipped: bool,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum Advance {
    Play(PendingPlay),
    RepeatCurrent,
    NeedsRadio,
    Ended,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum Previous {
    Restart,
    Play(PendingPlay),
}

pub type Reachable<'a> = &'a dyn Fn(&TidalTrack) -> bool;

impl QueueModel {
    pub(super) fn is_usable(&self, track: &TidalTrack, is_reachable: Reachable) -> bool {
        !self.is_skippable(track) && is_reachable(track)
    }

    pub fn commit_play(&mut self, entry: Entry, pushes_history: bool) {
        if let Some(previous) = self.current.take() {
            if pushes_history && !previous.has_failed {
                self.history.push(previous);
                if self.history.len() > MAX_HISTORY {
                    self.history.remove(0);
                }
            }
        }
        self.current = Some(PlayedTrack {
            entry,
            playing_from: self.source.clone(),
            context_from: self.context_source.clone(),
            has_failed: false,
            is_stamped: true,
        });
    }

    pub fn advance(
        &mut self,
        options: AdvanceOptions,
        is_reachable: Reachable,
        random: &mut impl Random,
    ) -> Advance {
        if self.repeat == super::Repeat::One && !options.is_explicit && self.current.is_some() {
            return Advance::RepeatCurrent;
        }
        if options.is_explicit {
            self.failures = 0;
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
                has_skipped |= !super::is_video(&entry.track) && !self.content.blocks(&entry.track);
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
            self.commit_play(entry.clone(), true);
            return Advance::Play(PendingPlay {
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
            let is_autoplay = self.autoplay_ids.remove(&entry.track.id);
            self.drop_from_original(entry.qid);
            if self.is_skippable(&entry.track) {
                has_skipped |= !super::is_video(&entry.track) && !self.content.blocks(&entry.track);
                continue;
            }
            if !is_reachable(&entry.track) {
                has_skipped = true;
                continue;
            }
            self.commit_play(entry.clone(), true);
            return Advance::Play(PendingPlay {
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
            return self.advance(explicit, is_reachable, random);
        }
        if self.repeat == super::Repeat::All {
            return self.restart_source(is_reachable, random);
        }
        if self.autoplay && self.track_mix_id().is_some() {
            return Advance::NeedsRadio;
        }
        Advance::Ended
    }

    fn restart_source(&mut self, is_reachable: Reachable, random: &mut impl Random) -> Advance {
        let source = self.context_source.clone().or_else(|| self.source.clone());
        let source_tracks: Vec<TidalTrack> = source
            .as_ref()
            .map(|list| list.tracks.iter().map(|e| e.track.clone()).collect())
            .unwrap_or_default();
        let has_source = !source_tracks.is_empty();
        let raw: Vec<TidalTrack> = if has_source {
            source_tracks
        } else {
            self.history
                .iter()
                .map(|played| played.entry.track.clone())
                .chain(self.current_track().cloned())
                .collect()
        };
        let all: Vec<TidalTrack> = raw
            .into_iter()
            .filter(|track| self.is_usable(track, is_reachable))
            .collect();
        if all.is_empty() {
            return Advance::Ended;
        }
        let entries = self.stamp_all(all);
        let mut ordered = if self.shuffle {
            random.shuffle(entries.clone())
        } else {
            entries.clone()
        };
        let first = ordered.remove(0);
        self.original = self
            .shuffle
            .then(|| entries.into_iter().filter(|e| e.qid != first.qid).collect());
        self.context = ordered;
        if !has_source {
            self.history.clear();
        }
        self.commit_play(first.clone(), has_source);
        Advance::Play(PendingPlay {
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
