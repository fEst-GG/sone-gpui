use gpui_kit::*;
use sone_core::SoneError;
use tidal_client::tidal_api::TidalTrack;

use super::model::{AdvanceOptions, AdvanceResult, PendingPlay, StepBackResult};
use super::source::resolve_stream;
use super::PlaybackRequested;
use super::{Player, RESTART_THRESHOLD_SECS};
use crate::backend::AppState;
use crate::collection::Library;
use crate::offline::Downloads;
use crate::toast::{ToastKind, Toaster};

const MIN_RESUME_SECS: f32 = 1.;
const MIN_REMAINING_SECS: f32 = 2.;

impl Player {
    pub(super) fn start_current(&mut self, allows_local: bool, cx: &mut Context<Self>) {
        let should_keep_play = std::mem::take(&mut self.should_keep_play);
        let Some((track_id, offers_hi_res)) = self
            .current_track()
            .map(|track| (track.id, track.offers_hi_res()))
        else {
            return;
        };
        if !should_keep_play {
            self.report_stopped(cx);
        }
        self.play_generation += 1;
        self.position_generation += 1;
        self.position_secs = self.resume_position_secs.unwrap_or(0.);
        self.restored_position_secs = None;
        self.stream_info = None;
        self.pending_stream_info = None;
        self.start_error = None;
        self.is_local_start = false;
        self.is_playing = true;
        self.is_starting = true;
        self.is_stopped = false;
        self.gapless.reset();
        self.resume_task = None;
        self.retry_task = None;
        self.play_request = None;
        self.device_busy_retries = 0;
        self.schedule_queue_save(cx);
        self.schedule_position_save(cx);
        cx.notify();

        let generation = self.play_generation;
        let state = AppState::global(cx);
        state.audio_commands.supersede(generation);
        let offline = allows_local.then(|| state.offline.clone());
        let stream_request = state.spawn(resolve_stream(
            state.tidal_client.clone(),
            offline,
            track_id,
            self.quality_ceiling.clone(),
            offers_hi_res,
            self.can_stream_dash,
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
            this.update(cx, |this, cx| {
                if this.play_generation == generation {
                    let gain =
                        stream.gain(this.model.uses_track_gain(), this.is_normalization_enabled);
                    if !stream.is_local {
                        Library::global(cx).update(cx, Library::mark_reachable);
                    }
                    this.is_local_start = stream.is_local;
                    this.pending_stream_info = Some(stream.stream_info);
                    this.play_request = Some((stream.uri.clone(), gain.norm_gain));
                    AppState::global(cx).audio_commands.play(
                        generation,
                        stream.uri,
                        gain.norm_gain,
                        this.resume_position_secs,
                    );
                }
            })
            .ok();
        }));
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.report_stopped(cx);
        self.halt(cx);
    }

    fn halt(&mut self, cx: &mut Context<Self>) {
        let was_stopped = self.is_stopped;
        self.is_start_chosen = true;
        self.play_generation += 1;
        AppState::global(cx)
            .audio_commands
            .supersede(self.play_generation);
        self._play_task = None;
        self.resume_task = None;
        self.retry_task = None;
        self.play_request = None;
        self.model.clear_checkpoint();
        self.gapless.reset();
        self.is_starting = false;
        self.is_local_start = false;
        self.is_playing = false;
        self.is_stopped = true;
        self.stream_info = None;
        self.pending_stream_info = None;
        self.schedule_position_save(cx);
        if !was_stopped {
            AppState::global(cx).audio_commands.stop();
        }
        cx.notify();
    }

    pub(super) fn interrupt(&mut self, cx: &mut Context<Self>) {
        let duration_secs = self.current_track().map_or(0, |track| track.duration) as f32;
        let is_resumable = self.position_secs > MIN_RESUME_SECS
            && self.position_secs < duration_secs - MIN_REMAINING_SECS;
        if !is_resumable {
            self.stop(cx);
            return;
        }
        self.is_starting = false;
        self.is_playing = false;
        self.report_toggled(cx);
        self.halt(cx);
        self.restored_position_secs = Some(self.position_secs);
    }

    pub fn suspend(&mut self, cx: &mut Context<Self>) {
        if self.is_stopped {
            self.report_stopped(cx);
            return;
        }
        self.restored_position_secs = Some(self.position_secs);
        self.stop(cx);
    }

    pub(super) fn begin_pending(&mut self, pending: PendingPlay, cx: &mut Context<Self>) {
        if pending.has_skipped {
            Toaster::show("Track unavailable — skipping", ToastKind::Info, cx);
        }
        self.resume_position_secs = None;
        self.is_start_chosen = pending.is_chosen_by_user;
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
                self.is_start_chosen = false;
                self.start_current(true, cx);
            }
            AdvanceResult::NeedsRadio => self.start_radio(cx),
            AdvanceResult::Ended => {
                self.position_secs = 0.;
                self.stop(cx);
                self.notify_queue_changed(cx);
            }
        }
    }

    pub fn play_next(&mut self, cx: &mut Context<Self>) {
        cx.emit(PlaybackRequested);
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
        cx.emit(PlaybackRequested);
        if self.position_secs > RESTART_THRESHOLD_SECS && !self.is_stopped {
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
}
