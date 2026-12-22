mod audio_engine;
#[cfg(test)]
mod audio_error_tests;
mod content;
#[cfg(test)]
pub(crate) mod content_tests;
mod events;
mod failure;
mod gapless;
mod lifecycle;
mod model;
mod modes;
mod normalization;
#[cfg(test)]
mod normalization_tests;
mod notices;
#[cfg(test)]
pub(crate) mod notification_tests;
mod persist;
mod preview;
mod queue;
mod queue_screen;
mod source;
#[cfg(test)]
mod source_tests;
mod start;
#[cfg(test)]
pub(crate) mod tests;
mod volume;

use std::time::{Duration, Instant};

use gpui_kit::*;
use sone_audio::audio::AudioPlayer;
use tidal_client::tidal_api::{StreamInfo, TidalTrack};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::oneshot;

#[cfg(test)]
pub use audio_engine::AudioCall;
pub use audio_engine::{start_audio_engine, AudioCommandQueue, AudioEvent};
pub use content::BLOCKED_OPACITY;
pub use lifecycle::{PlayEvent, PlayStart};
pub use model::{is_unavailable_now, is_video, ContentPrefs, PlaybackSource, Repeat};
pub use preview::{is_subscription_preview, PREVIEW_NOTE};

use crate::backend::AppState;
use gapless::GaplessSlot;
use model::{QueueModel, SystemRandom};

const POSITION_POLL_INTERVAL: Duration = Duration::from_millis(500);
pub(super) const RESTART_THRESHOLD_SECS: f32 = 3.;

#[derive(Debug, Clone, Copy)]
pub struct GaplessSettings {
    pub is_gapless: bool,
    pub is_exclusive: bool,
    pub is_bit_perfect: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seeked {
    pub position_secs: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionChanged;

#[derive(Debug, Clone, PartialEq)]
pub struct PipelineFailed {
    pub payload: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PipelineFinished;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaybackRequested;

pub struct Player {
    model: QueueModel,
    random: SystemRandom,
    gapless: GaplessSlot,
    is_gapless_enabled: bool,
    restored_position_secs: Option<f32>,
    queue_save_task: Option<Task<()>>,
    position_save_task: Option<Task<()>>,
    is_playing: bool,
    is_starting: bool,
    is_stopped: bool,
    play_generation: u64,
    position_generation: u64,
    position_secs: f32,
    volume: f32,
    pre_mute_volume: f32,
    stream_info: Option<StreamInfo>,
    pending_stream_info: Option<StreamInfo>,
    preview_notice: preview::PreviewNotice,
    start_error: Option<String>,
    is_local_start: bool,
    is_play_reported: bool,
    is_start_chosen: bool,
    should_keep_play: bool,
    resume_position_secs: Option<f32>,
    stream_start_time: Option<Instant>,
    save_ticks: u32,
    resume_task: Option<Task<()>>,
    held_qid: Option<u64>,
    retry_task: Option<Task<()>>,
    play_request: Option<(String, f64)>,
    device_busy_retries: u8,
    quality_ceiling: String,
    can_stream_dash: bool,
    is_normalization_enabled: bool,
    is_bit_perfect: bool,
    _play_task: Option<Task<()>>,
    _event_task: Task<()>,
    _quit_subscription: Subscription,
    _position_task: Task<()>,
}

impl EventEmitter<Seeked> for Player {}
impl EventEmitter<PositionChanged> for Player {}
impl EventEmitter<PlayEvent> for Player {}
impl EventEmitter<PipelineFailed> for Player {}
impl EventEmitter<PipelineFinished> for Player {}
impl EventEmitter<PlaybackRequested> for Player {}

impl Player {
    pub fn new(
        events: UnboundedReceiver<AudioEvent>,
        volume: f32,
        quality_ceiling: String,
        is_normalization_enabled: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let event_task = cx.spawn(async move |this, cx| {
            let mut events = events;
            while let Some(event) = events.recv().await {
                let is_alive = this
                    .update(cx, |this, cx| this.handle_audio_event(event, cx))
                    .is_ok();
                if !is_alive {
                    break;
                }
            }
        });
        let position_task = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(POSITION_POLL_INTERVAL).await;
            this.update(cx, |this, cx| this.save_position_on_tick(cx))
                .ok();
            let Ok(generation) = this.read_with(cx, |this, _| {
                (this.is_playing && !this.is_starting).then_some(this.position_generation)
            }) else {
                break;
            };
            let Some(generation) = generation else {
                continue;
            };
            let (reply, position) = oneshot::channel();
            cx.read_global(|state: &AppState, _| state.audio_commands.query_position(reply));
            if let Ok(Ok(position_secs)) = position.await {
                this.update(cx, |this, cx| {
                    if this.position_generation == generation {
                        this.apply_polled_position(position_secs, cx);
                    }
                })
                .ok();
            }
        });
        Self {
            model: QueueModel::new(),
            random: SystemRandom::new(),
            gapless: GaplessSlot::default(),
            is_gapless_enabled: true,
            restored_position_secs: None,
            queue_save_task: None,
            position_save_task: None,
            is_playing: false,
            is_starting: false,
            is_stopped: true,
            play_generation: 0,
            position_generation: 0,
            position_secs: 0.,
            volume,
            pre_mute_volume: 0.,
            stream_info: None,
            pending_stream_info: None,
            preview_notice: preview::PreviewNotice::new(),
            start_error: None,
            is_local_start: false,
            is_play_reported: false,
            is_start_chosen: true,
            should_keep_play: false,
            resume_position_secs: None,
            stream_start_time: None,
            save_ticks: 0,
            resume_task: None,
            held_qid: None,
            retry_task: None,
            play_request: None,
            device_busy_retries: 0,
            quality_ceiling,
            can_stream_dash: true,
            is_normalization_enabled,
            is_bit_perfect: false,
            _play_task: None,
            _event_task: event_task,
            _quit_subscription: cx.on_app_quit(|this, cx| this.save_on_quit(cx)),
            _position_task: position_task,
        }
    }

    #[cfg(test)]
    pub fn model(&self) -> &QueueModel {
        &self.model
    }

    #[cfg(test)]
    pub fn armed_track_id(&self) -> Option<u64> {
        self.gapless.armed_track_id()
    }

    #[cfg(test)]
    pub fn queue_len(&self) -> usize {
        self.model.manual().len()
            + self.model.context().len()
            + usize::from(self.model.current().is_some())
    }

    pub fn current_track(&self) -> Option<&TidalTrack> {
        self.model.current_track()
    }

    pub fn current_entry_id(&self) -> Option<u64> {
        self.model.current().map(|entry| entry.qid)
    }

    pub fn source(&self) -> Option<&PlaybackSource> {
        self.model.source().map(|list| &list.source)
    }

    pub fn is_playing(&self) -> bool {
        self.is_playing
    }

    pub fn is_stopped(&self) -> bool {
        self.is_stopped
    }

    pub fn is_position_running(&self) -> bool {
        self.is_playing && !self.is_starting
    }

    pub fn position_secs(&self) -> f32 {
        self.position_secs
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn is_bit_perfect(&self) -> bool {
        self.is_bit_perfect
    }

    pub fn stream_info(&self) -> Option<&StreamInfo> {
        self.stream_info.as_ref()
    }

    pub(crate) fn apply_polled_position(&mut self, position_secs: f32, cx: &mut Context<Self>) {
        if self.is_playing {
            self.position_secs = position_secs;
            cx.emit(PositionChanged);
        }
    }

    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        if self.model.current().is_none() || self.resume_task.is_some() {
            return;
        }
        if self.is_stopped {
            cx.emit(PlaybackRequested);
            self.resume_position_secs = self.restored_position_secs.take();
            self.should_keep_play = true;
            self.start_current(true, cx);
            return;
        }
        self.is_playing = !self.is_playing;
        self.report_toggled(cx);
        self.schedule_position_save(cx);
        cx.notify();
        if self.is_starting {
            if !self.is_playing {
                self.send_audio_command(cx, |audio_player| audio_player.pause());
            }
            return;
        }
        if self.is_playing {
            self.send_audio_command(cx, |audio_player| audio_player.resume());
        } else {
            self.send_audio_command(cx, |audio_player| audio_player.pause());
        }
    }

    pub fn resume(&mut self, cx: &mut Context<Self>) {
        if !self.is_playing {
            self.toggle_play(cx);
        }
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) {
        if self.resume_task.take().is_some() {
            return;
        }
        if self.is_playing {
            self.toggle_play(cx);
        }
    }

    pub fn seek(&mut self, position_secs: f32, cx: &mut Context<Self>) {
        if self.current_track().is_none() || self.is_starting {
            return;
        }
        self.position_generation += 1;
        self.position_secs = position_secs;
        cx.emit(Seeked { position_secs });
        cx.notify();
        if self.is_stopped {
            self.restored_position_secs = (position_secs > 0.).then_some(position_secs);
            self.schedule_position_save(cx);
            return;
        }
        self.send_audio_command(cx, move |audio_player| audio_player.seek(position_secs));
    }

    #[cfg(test)]
    pub(crate) fn force_position(
        &mut self,
        position_secs: f32,
        is_playing: bool,
        cx: &mut Context<Self>,
    ) {
        self.is_starting = false;
        self.is_playing = is_playing;
        self.position_secs = position_secs;
        cx.notify();
    }

    pub fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        self.volume = volume;
        cx.notify();
        if !self.is_bit_perfect {
            AppState::global(cx).audio_commands.set_volume(volume);
        }
    }

    pub fn apply_gapless_settings(&mut self, settings: GaplessSettings, cx: &mut Context<Self>) {
        self.is_gapless_enabled =
            settings.is_gapless && !settings.is_exclusive && !settings.is_bit_perfect;
        self.is_bit_perfect = settings.is_bit_perfect;
        self.refresh_gapless(cx);
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn set_quality_ceiling(&mut self, quality_ceiling: String, cx: &mut Context<Self>) {
        self.quality_ceiling = quality_ceiling;
        self.gapless.reset();
        self.refresh_gapless(cx);
    }

    #[cfg(test)]
    pub fn quality_ceiling(&self) -> &str {
        &self.quality_ceiling
    }

    pub fn set_can_stream_dash(&mut self, can_stream_dash: bool) {
        self.can_stream_dash = can_stream_dash;
    }

    pub fn handle_proxy_change(&mut self, can_stream_dash: bool, cx: &mut Context<Self>) {
        self.can_stream_dash = can_stream_dash;
        self.gapless.reset();
        self.refresh_gapless(cx);
    }

    fn send_audio_command(
        &self,
        cx: &mut Context<Self>,
        command: impl FnOnce(&AudioPlayer) -> Result<(), String> + Send + 'static,
    ) {
        AppState::global(cx).audio_commands.send(command);
    }
}
