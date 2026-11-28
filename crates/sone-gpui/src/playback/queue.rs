use gpui_kit::Context;
use tidal_client::tidal_api::TidalTrack;

use super::model::{AdvanceOptions, PlaybackSource};
use super::PlaybackRequested;
use super::Player;

impl Player {
    pub(super) fn notify_queue_changed(&mut self, cx: &mut Context<Self>) {
        self.schedule_queue_save(cx);
        self.refresh_gapless(cx);
        cx.notify();
    }

    pub fn play_queue(
        &mut self,
        queue: Vec<TidalTrack>,
        index: usize,
        source: PlaybackSource,
        cx: &mut Context<Self>,
    ) {
        cx.emit(PlaybackRequested);
        let block_reason = queue
            .get(index)
            .and_then(|track| self.content_prefs().block_reason(track));
        if let Some(reason) = block_reason {
            Self::show_blocked(reason, cx);
            return;
        }
        let pending = self
            .model
            .play_from_source(queue, index, source, &mut self.random);
        if let Some(pending) = pending {
            self.begin_pending(pending, cx);
        }
    }

    pub fn play_all(
        &mut self,
        queue: Vec<TidalTrack>,
        source: PlaybackSource,
        is_shuffled: bool,
        cx: &mut Context<Self>,
    ) {
        cx.emit(PlaybackRequested);
        let prefs = self.content_prefs();
        let reason = queue.iter().find_map(|track| prefs.block_reason(track));
        let pending = self
            .model
            .play_all(queue, source, is_shuffled, &mut self.random);
        match (pending, reason) {
            (Some(pending), _) => self.begin_pending(pending, cx),
            (None, Some(reason)) => Self::show_blocked(reason, cx),
            (None, None) => {}
        }
    }

    pub fn insert_next(&mut self, tracks: Vec<TidalTrack>, cx: &mut Context<Self>) {
        let held_qid = self
            .resume_task
            .is_some()
            .then_some(self.held_qid)
            .flatten();
        self.model.play_next_in_queue(tracks, None, held_qid);
        self.start_if_silent(cx);
    }

    pub fn add_to_queue(&mut self, tracks: Vec<TidalTrack>, cx: &mut Context<Self>) {
        self.model.add_to_queue(tracks, None);
        self.start_if_silent(cx);
    }

    pub fn add_to_queue_from(
        &mut self,
        tracks: Vec<TidalTrack>,
        source: PlaybackSource,
        cx: &mut Context<Self>,
    ) {
        self.model.add_to_queue(tracks, Some(source));
        self.start_if_silent(cx);
    }

    fn start_if_silent(&mut self, cx: &mut Context<Self>) {
        if self.current_track().is_some() {
            self.notify_queue_changed(cx);
            return;
        }
        cx.emit(PlaybackRequested);
        self.advance(AdvanceOptions::default(), cx);
    }

    pub fn extend_source(
        &mut self,
        kind: &str,
        source_id: &str,
        tracks: &[TidalTrack],
        cx: &mut Context<Self>,
    ) {
        self.model
            .extend_source(kind, source_id, tracks, &mut self.random);
        self.notify_queue_changed(cx);
    }

    pub fn follow_source_order(
        &mut self,
        kind: &str,
        source_id: &str,
        order: &[TidalTrack],
        cx: &mut Context<Self>,
    ) {
        self.model.follow_source_order(kind, source_id, order);
        self.notify_queue_changed(cx);
    }

    pub fn source_track_count(&self, kind: &str, source_id: &str) -> Option<usize> {
        self.model.source_track_count(kind, source_id)
    }

    pub fn append_to_source(
        &mut self,
        kind: &str,
        source_id: &str,
        queued_count: usize,
        tracks: Vec<TidalTrack>,
        cx: &mut Context<Self>,
    ) -> bool {
        let model = &mut self.model;
        let is_appended =
            model.append_to_source(kind, source_id, queued_count, tracks, &mut self.random);
        if is_appended {
            self.notify_queue_changed(cx);
        }
        is_appended
    }
}
