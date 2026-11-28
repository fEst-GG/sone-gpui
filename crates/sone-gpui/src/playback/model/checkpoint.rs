use super::{PlayedTrack, QueueEntry, QueueModel, SharedSource, MAX_HISTORY};

pub(super) type Sources = (Option<SharedSource>, Option<SharedSource>);

#[allow(clippy::large_enum_variant)]
pub(super) enum PlayOrigin {
    Direct,
    Manual,
    Context { original_index: Option<usize> },
    StepBack { history_entry: Option<PlayedTrack> },
}

pub(super) struct PlayCheckpoint {
    previous: Option<PlayedTrack>,
    has_pushed_history: bool,
    evicted_history: Option<PlayedTrack>,
    sources: Sources,
    origin: PlayOrigin,
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Rollback {
    InPlace,
    RestoredManual,
    RestoredContext,
    Reverted,
    Direct(QueueEntry),
}

impl PlayCheckpoint {
    pub(super) fn replace_sources(&mut self, replace: &mut impl FnMut(&mut Option<SharedSource>)) {
        replace(&mut self.sources.0);
        replace(&mut self.sources.1);
        if let Some(previous) = self.previous.as_mut() {
            replace(&mut previous.source);
            replace(&mut previous.context_source);
        }
        if let PlayOrigin::StepBack {
            history_entry: Some(entry),
        } = &mut self.origin
        {
            replace(&mut entry.source);
            replace(&mut entry.context_source);
        }
    }
}

impl QueueModel {
    pub(super) fn sources(&self) -> Sources {
        (self.source.clone(), self.context_source.clone())
    }

    pub fn clear_checkpoint(&mut self) {
        self.checkpoint = None;
    }

    pub fn commit_play(&mut self, entry: QueueEntry, pushes_history: bool) {
        let sources = self.sources();
        self.commit_from(entry, pushes_history, PlayOrigin::Direct, sources);
    }

    pub(super) fn commit_from(
        &mut self,
        entry: QueueEntry,
        pushes_history: bool,
        origin: PlayOrigin,
        sources: Sources,
    ) {
        let previous = self.current.take();
        let has_pushed_history = pushes_history && previous.as_ref().is_some_and(|p| !p.has_failed);
        let mut evicted_history = None;
        if has_pushed_history {
            self.history.extend(previous.clone());
            if self.history.len() > MAX_HISTORY {
                evicted_history = Some(self.history.remove(0));
            }
        }
        self.checkpoint = Some(PlayCheckpoint {
            previous,
            has_pushed_history,
            evicted_history,
            sources,
            origin,
        });
        self.current = Some(PlayedTrack {
            entry,
            source: self.source.clone(),
            context_source: self.context_source.clone(),
            has_failed: false,
            has_source: true,
        });
    }

    pub fn roll_back_play(&mut self) -> Rollback {
        let Some(checkpoint) = self.checkpoint.take() else {
            return Rollback::InPlace;
        };
        let Some(failed) = self.current.take() else {
            return Rollback::InPlace;
        };
        if checkpoint.has_pushed_history {
            self.history.pop();
            if let Some(evicted) = checkpoint.evicted_history {
                self.history.insert(0, evicted);
            }
        }
        let qid = checkpoint.previous.as_ref().map(|played| played.entry.qid);
        self.current = checkpoint.previous;
        if !matches!(checkpoint.origin, PlayOrigin::Direct) {
            (self.source, self.context_source) = checkpoint.sources;
        }
        match checkpoint.origin {
            PlayOrigin::Direct => Rollback::Direct(failed.entry),
            PlayOrigin::Manual => {
                self.manual.insert(0, failed.entry);
                Rollback::RestoredManual
            }
            PlayOrigin::Context { original_index } => {
                if let (Some(index), Some(original)) = (original_index, self.original.as_mut()) {
                    original.insert(index.min(original.len()), failed.entry.clone());
                }
                self.context.insert(0, failed.entry);
                Rollback::RestoredContext
            }
            PlayOrigin::StepBack { history_entry } => {
                self.manual.retain(|entry| Some(entry.qid) != qid);
                if let Some(qid) = qid {
                    if self.context.first().is_some_and(|entry| entry.qid == qid) {
                        self.context.remove(0);
                    }
                    self.drop_from_original(qid);
                }
                self.history.extend(history_entry);
                Rollback::Reverted
            }
        }
    }
}
