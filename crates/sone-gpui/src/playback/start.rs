use gpui_kit::*;
use sone_core::SoneError;
use tidal_client::tidal_api::TidalTrack;

use super::model::{AdvanceOptions, AdvanceResult, PendingPlay, StepBackResult};
use super::source::resolve_stream;
use super::{Player, RESTART_THRESHOLD_SECS};
use crate::backend::AppState;
use crate::collection::Library;
use crate::offline::Downloads;
use crate::toast::{ToastKind, Toaster};

impl Player {
    pub(super) fn start_current(&mut self, allows_local: bool, cx: &mut Context<Self>) {
        let Some(track_id) = self.current_track().map(|track| track.id) else {
            return;
        };
        self.end_local_play(self.position_secs, cx).detach();
        self.play_generation += 1;
        self.position_generation += 1;
        self.position_secs = self.resume_position_secs.unwrap_or(0.);
        self.stream_info = None;
        self.pending_stream_info = None;
        self.start_error = None;
        self.is_local_start = false;
        self.is_playing = true;
        self.is_starting = true;
        self.is_stopped = false;
        self.gapless.reset();
        self.schedule_queue_save(cx);
        self.schedule_position_save(cx);
        cx.notify();

        let generation = self.play_generation;
        let state = AppState::global(cx);
        state.audio_commands.supersede(generation);
        let gain_mode = (self.model.uses_track_gain(), self.is_normalization_enabled);
        let offline = allows_local.then(|| state.offline.clone());
        let stream_request = state.spawn(resolve_stream(
            state.tidal_client.clone(),
            offline,
            track_id,
            self.quality_ceiling.clone(),
        ));
        self._play_task = Some(cx.spawn(async move |this, cx| {
            let stream = match stream_request.await {
                Ok(Ok(stream)) => stream,
                Ok(Err(error)) => {
                    this.update(cx, |this, cx| this.fail_start(track_id, &error, cx))
                        .ok();
                    return;
                }
                Err(message) => {
                    let error = SoneError::Audio(message);
                    this.update(cx, |this, cx| this.fail_start(track_id, &error, cx))
                        .ok();
                    return;
                }
            };
            let gain = stream.gain(gain_mode.0, gain_mode.1);
            this.update(cx, |this, cx| {
                if this.play_generation == generation {
                    if !stream.is_local {
                        Library::global(cx).update(cx, Library::mark_reachable);
                    }
                    this.is_local_start = stream.is_local;
                    this.pending_stream_info = Some(stream.stream_info);
                    AppState::global(cx).audio_commands.play(
                        generation,
                        stream.uri,
                        gain.norm_gain,
                    );
                }
            })
            .ok();
        }));
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.end_local_play(self.position_secs, cx).detach();
        self.play_generation += 1;
        AppState::global(cx)
            .audio_commands
            .supersede(self.play_generation);
        self._play_task = None;
        self.gapless.reset();
        self.is_starting = false;
        self.is_local_start = false;
        self.is_playing = false;
        self.is_stopped = true;
        self.stream_info = None;
        self.pending_stream_info = None;
        self.schedule_position_save(cx);
        AppState::global(cx).audio_commands.stop();
        cx.notify();
    }

    pub(super) fn begin_pending(&mut self, pending: PendingPlay, cx: &mut Context<Self>) {
        if pending.has_skipped {
            Toaster::show("Track unavailable — skipping", ToastKind::Info, cx);
        }
        self.resume_position_secs = None;
        self.restored_position_secs = None;
        self.start_current(true, cx);
        self.notify_queue_changed(cx);
    }

    pub(super) fn advance(&mut self, options: AdvanceOptions, cx: &mut Context<Self>) {
        let downloads = Downloads::global(cx);
        let downloads = downloads.read(cx);
        let is_reachable = |track: &TidalTrack| downloads.is_playable(track.id, cx);
        let result = self.model.advance(options, &is_reachable, &mut self.random);
        match result {
            AdvanceResult::Play(pending) => self.begin_pending(pending, cx),
            AdvanceResult::RepeatCurrent => {
                self.resume_position_secs = None;
                self.start_current(true, cx);
            }
            AdvanceResult::NeedsRadio => self.start_radio(cx),
            AdvanceResult::Ended => {
                self.stop(cx);
                self.notify_queue_changed(cx);
            }
        }
    }

    pub fn play_next(&mut self, cx: &mut Context<Self>) {
        let options = AdvanceOptions {
            is_explicit: true,
            is_context_first: false,
        };
        self.advance(options, cx);
    }

    pub fn play_previous(&mut self, cx: &mut Context<Self>) {
        if self.current_track().is_none() {
            return;
        }
        if self.position_secs > RESTART_THRESHOLD_SECS {
            self.seek(0., cx);
            return;
        }
        let downloads = Downloads::global(cx);
        let downloads = downloads.read(cx);
        let is_reachable = |track: &TidalTrack| downloads.is_playable(track.id, cx);
        match self.model.step_back(&is_reachable) {
            StepBackResult::Play(pending) => self.begin_pending(pending, cx),
            StepBackResult::Restart => self.seek(0., cx),
        }
    }

    fn start_radio(&mut self, cx: &mut Context<Self>) {
        let Some(mix_id) = self.model.track_mix_id() else {
            self.stop(cx);
            return;
        };
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let request = state.spawn(async move { client.get_mix_items(&mix_id).await });
        let generation = self.play_generation;
        self._play_task = Some(cx.spawn(async move |this, cx| {
            let radio = request.await.ok().and_then(|result| result.ok());
            this.update(cx, |this, cx| {
                if this.play_generation != generation {
                    return;
                }
                let pending = radio.and_then(|mix| this.model.begin_radio(mix.tracks));
                match pending {
                    Some(pending) => this.begin_pending(pending, cx),
                    None => this.stop(cx),
                }
            })
            .ok();
        }));
    }

    pub(super) fn fail_start(&mut self, track_id: u64, error: &SoneError, cx: &mut Context<Self>) {
        log::error!(
            "[playback] track {track_id} did not start: {}",
            error.log_safe()
        );
        if self.replay_from_network(0., cx) {
            return;
        }
        if !error.is_terminal_unplayable() {
            self.stop(cx);
            return;
        }
        self.model.mark_current_failed();
        if self.model.record_failure() {
            Toaster::show(
                "Multiple tracks failed to play — stopped",
                ToastKind::Error,
                cx,
            );
            self.stop(cx);
            return;
        }
        self.advance(AdvanceOptions::default(), cx);
    }
}
