use gpui_kit::{Context, Task};
use sone_core::now_secs;
use sone_store::OfflinePlay;

use super::Player;
use crate::backend::AppState;

pub(super) struct LocalPlay {
    track_id: u64,
    source_id: Option<String>,
    quality: Option<String>,
    started_at_secs: u64,
}

impl Player {
    pub(super) fn begin_local_play(&mut self) {
        let Some(track) = self.current_track() else {
            return;
        };
        self.local_play = Some(LocalPlay {
            track_id: track.id,
            source_id: self.model.source().map(|list| list.source.id.clone()),
            quality: self
                .stream_info
                .as_ref()
                .and_then(|info| info.audio_quality.clone()),
            started_at_secs: now_secs(),
        });
    }

    pub(super) fn end_local_play(
        &mut self,
        end_position_secs: f32,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let Some(local_play) = self.local_play.take() else {
            return Task::ready(());
        };
        let play = OfflinePlay {
            track_id: local_play.track_id,
            source_id: local_play.source_id,
            quality: local_play.quality,
            started_at_secs: local_play.started_at_secs,
            ended_at_secs: now_secs(),
            end_position_secs: end_position_secs.into(),
        };
        let collection = AppState::global(cx).collection.clone();
        cx.background_executor().spawn(async move {
            if let Err(e) = collection.store().record_offline_play(&play) {
                log::warn!("[playback] an offline play was not recorded: {e}");
            }
        })
    }
}
