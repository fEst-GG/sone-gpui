use std::time::Duration;

use gpui_kit::Context;
use sone_core::SoneError;

use super::failure::DEVICE_BUSY;
use super::model::AdvanceOptions;
use super::notices::{describe_audio_error, is_early_end, show_audio_notice};
use super::preview::is_preview;
use super::{AudioEvent, PipelineFailed, PipelineFinished, Player, Seeked};
use crate::settings::AppSettings;
use crate::signal_path::SignalPathPanel;
use crate::toast::{ToastKind, Toaster};

const SIGNAL_PATH_EVENT: &str = "signal-path-changed";
const STREAM_RENEWAL_AGE: Duration = Duration::from_secs(60);

impl Player {
    #[cfg(test)]
    pub fn play_generation(&self) -> u64 {
        self.play_generation
    }

    #[cfg(test)]
    pub fn has_pending_retry(&self) -> bool {
        self.retry_task.is_some() || self.play_request.is_some()
    }

    #[cfg(test)]
    pub fn is_start_pending(&self) -> bool {
        self._play_task.is_some()
    }

    #[cfg(test)]
    pub fn is_stream_resolved(&self) -> bool {
        self.pending_stream_info.is_some()
    }

    fn finish_start(&mut self, cx: &mut Context<Self>) {
        if let Some(payload) = self.start_error.take() {
            log::error!("[playback] audio error while starting: {payload}");
            let position_secs = self.resume_position_secs.unwrap_or(0.);
            if !self.replay_from_network(position_secs, cx) {
                self.fail_playback(&payload, cx);
            }
            return;
        }
        self.is_starting = false;
        self.stream_start_time = Some(cx.background_executor().now());
        self.model.clear_checkpoint();
        self.stream_info = self.pending_stream_info.take();
        self.notify_preview(cx);
        self.report_started(cx);
        if let Some(position_secs) = self.resume_position_secs.take() {
            cx.emit(Seeked { position_secs });
        }
        if self.is_playing {
            self.send_audio_command(cx, |audio_player| audio_player.resume());
        } else {
            self.send_audio_command(cx, |audio_player| audio_player.pause());
        }
        self.refresh_gapless(cx);
        cx.notify();
    }

    pub(super) fn notify_preview(&mut self, cx: &mut Context<Self>) {
        if self.preview_notice.should_show(self.stream_info.as_ref()) {
            super::preview::show_preview_notice(cx);
        }
    }

    pub(super) fn replay_from_network(
        &mut self,
        position_secs: f32,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_local = std::mem::take(&mut self.is_local_start);
        if !is_local || self.is_stopped || self.current_track().is_none() {
            return false;
        }
        self.restart_at(position_secs, false, cx);
        true
    }

    fn renew_stream(&mut self, cx: &mut Context<Self>) -> bool {
        let now = cx.background_executor().now();
        let may_have_expired = self
            .stream_start_time
            .is_some_and(|start_time| now - start_time >= STREAM_RENEWAL_AGE);
        if !may_have_expired {
            return false;
        }
        log::info!(
            "[playback] renewing the stream at {:.1}s",
            self.position_secs
        );
        self.restart_at(self.position_secs, true, cx);
        true
    }

    fn restart_at(&mut self, position_secs: f32, allows_local: bool, cx: &mut Context<Self>) {
        let is_playing = self.is_playing;
        self.should_keep_play = true;
        self.resume_position_secs = (position_secs > 0.).then_some(position_secs);
        self.start_current(allows_local, cx);
        self.is_playing = is_playing;
    }

    fn fail_playback(&mut self, payload: &str, cx: &mut Context<Self>) {
        let is_proxy_enabled = AppSettings::try_global(cx)
            .is_some_and(|settings| settings.read(cx).get().proxy.enabled);
        let message = describe_audio_error(payload, is_proxy_enabled);
        Toaster::show(message, ToastKind::Error, cx);
        self.interrupt(cx);
    }

    fn finish_track(&mut self, cx: &mut Context<Self>) {
        self.report_finished(cx);
        self.advance(AdvanceOptions::default(), cx);
    }

    pub(super) fn handle_audio_event(&mut self, event: AudioEvent, cx: &mut Context<Self>) {
        let (name, payload) = match event {
            AudioEvent::PlayStarted { generation, result } => {
                if generation == self.play_generation && self.is_starting {
                    let track_id = self.current_track().map_or(0, |track| track.id);
                    match result {
                        Ok(()) => self.finish_start(cx),
                        Err(message) => {
                            let is_busy = message == DEVICE_BUSY;
                            if is_busy && self.retry_busy_device(generation, cx) {
                                return;
                            }
                            self.fail_start(track_id, &SoneError::Audio(message), cx)
                        }
                    }
                }
                return;
            }
            AudioEvent::CommandFailed { message } => {
                Toaster::show(message, ToastKind::Error, cx);
                return;
            }
            AudioEvent::Pipeline { name, payload } => (name, payload),
        };
        if name == SIGNAL_PATH_EVENT {
            SignalPathPanel::global(cx).update(cx, |panel, cx| panel.apply_event(&payload, cx));
            return;
        }
        if show_audio_notice(&name, &payload, cx) {
            return;
        }
        if self.is_stopped {
            match name.as_str() {
                "audio-error" => cx.emit(PipelineFailed { payload }),
                "track-finished" => cx.emit(PipelineFinished),
                _ => {}
            }
            return;
        }
        if self.is_starting {
            if name == "audio-error" && self.pending_stream_info.is_some() {
                self.start_error = Some(payload);
            }
            return;
        }
        match name.as_str() {
            "track-finished" => self.finish_track(cx),
            "audio-error" if is_early_end(&payload) && is_preview(self.stream_info.as_ref()) => {
                self.finish_track(cx)
            }
            "audio-error" => {
                log::error!("[playback] audio error: {payload}");
                let is_file_error = payload.contains(r#""playback_error""#);
                let is_restarted = is_file_error
                    && (self.replay_from_network(self.position_secs, cx) || self.renew_stream(cx));
                if !is_restarted {
                    self.fail_playback(&payload, cx);
                }
            }
            "track-advanced" => self.handle_gapless_advance(&payload, cx),
            _ => {}
        }
    }
}
