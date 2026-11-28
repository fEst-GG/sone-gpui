use gpui_kit::Context;
use tidal_client::tidal_api::TidalTrack;

use super::model::{PendingPlay, PlaybackSource, QueueEntry};
use super::PlaybackRequested;
use super::Player;

const HISTORY_SHOWN: usize = 10;

impl Player {
    pub fn manual_queue(&self) -> &[QueueEntry] {
        self.model.manual()
    }

    pub fn context_queue(&self) -> &[QueueEntry] {
        self.model.context()
    }

    pub fn context_source(&self) -> Option<&PlaybackSource> {
        self.model.context_source().map(|list| &list.source)
    }

    pub fn recent_history(&self) -> Vec<&TidalTrack> {
        let history = self.model.history();
        let start = history.len().saturating_sub(HISTORY_SHOWN);
        history[start..]
            .iter()
            .map(|played| &played.entry.track)
            .collect()
    }

    pub fn play_track(&mut self, track: TidalTrack, cx: &mut Context<Self>) {
        cx.emit(PlaybackRequested);
        let entry = self.model.adopt(track);
        let pending_play = PendingPlay {
            entry,
            is_chosen_by_user: true,
            has_skipped: false,
        };
        self.begin_pending(pending_play, cx);
    }

    pub fn play_queue_entry(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(pending) = self.model.play_at(index) {
            cx.emit(PlaybackRequested);
            self.begin_pending(pending, cx);
        }
    }

    pub fn remove_from_queue(&mut self, index: usize, cx: &mut Context<Self>) {
        self.model.remove_at(index);
        self.notify_queue_changed(cx);
    }

    pub fn reorder_queue(&mut self, order: &[u64], manual_count: usize, cx: &mut Context<Self>) {
        self.model.reorder(order, manual_count);
        self.notify_queue_changed(cx);
    }

    pub fn clear_queue(&mut self, cx: &mut Context<Self>) {
        self.resume_task = None;
        self.model.clear_queue();
        self.notify_queue_changed(cx);
    }
}
