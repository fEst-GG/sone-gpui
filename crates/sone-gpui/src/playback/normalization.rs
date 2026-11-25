use gpui_kit::*;

use super::source::compute_gain;
use super::Player;
use crate::backend::AppState;

impl Player {
    pub fn set_normalization(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        self.is_normalization_enabled = is_enabled;
        let playing_info = self
            .stream_info
            .as_ref()
            .or(self.pending_stream_info.as_ref());
        if let Some(info) = playing_info {
            let gain = compute_gain(info, self.model.uses_track_gain(), is_enabled);
            AppState::global(cx)
                .audio_commands
                .set_normalization_gain(gain.norm_gain);
        }
        self.rearm_gapless_gain(cx);
    }

    #[cfg(test)]
    pub fn is_normalization_enabled(&self) -> bool {
        self.is_normalization_enabled
    }
}
