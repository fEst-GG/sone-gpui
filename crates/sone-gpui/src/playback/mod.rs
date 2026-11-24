mod audio_engine;
mod events;
mod offline_play;
mod queue;
mod source;
#[cfg(test)]
mod tests;

use std::time::Duration;

use gpui_kit::*;
use sone_audio::audio::AudioPlayer;
use tidal_client::tidal_api::{StreamInfo, TidalTrack};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::oneshot;

pub use audio_engine::{start_audio_engine, AudioCommandQueue, AudioEvent};
pub use queue::is_video;

use crate::backend::AppState;
use crate::collection::Library;
use offline_play::LocalPlay;
use source::resolve_stream;

const POSITION_POLL_INTERVAL: Duration = Duration::from_millis(500);
const RESTART_THRESHOLD_SECS: f32 = 3.;

pub struct PlaybackSource {
    pub id: String,
    pub name: SharedString,
}

pub struct Player {
    queue: Vec<TidalTrack>,
    source_ids: Vec<u64>,
    tail_count: usize,
    current_index: Option<usize>,
    source: Option<PlaybackSource>,
    is_playing: bool,
    is_starting: bool,
    is_stopped: bool,
    play_generation: u64,
    position_generation: u64,
    position_secs: f32,
    volume: f32,
    stream_info: Option<StreamInfo>,
    pending_stream_info: Option<StreamInfo>,
    start_error: Option<String>,
    local_play: Option<LocalPlay>,
    is_local_start: bool,
    resume_position_secs: Option<f32>,
    quality_ceiling: String,
    is_normalization_enabled: bool,
    _play_task: Option<Task<()>>,
    _event_task: Task<()>,
    _quit_subscription: Subscription,
    _position_task: Task<()>,
}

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
                    if this.position_generation == generation && this.is_playing {
                        this.position_secs = position_secs;
                        cx.notify();
                    }
                })
                .ok();
            }
        });
        Self {
            queue: Vec::new(),
            source_ids: Vec::new(),
            tail_count: 0,
            current_index: None,
            source: None,
            is_playing: false,
            is_starting: false,
            is_stopped: true,
            play_generation: 0,
            position_generation: 0,
            position_secs: 0.,
            volume,
            stream_info: None,
            pending_stream_info: None,
            start_error: None,
            local_play: None,
            is_local_start: false,
            resume_position_secs: None,
            quality_ceiling,
            is_normalization_enabled,
            _play_task: None,
            _event_task: event_task,
            _quit_subscription: cx
                .on_app_quit(|this, cx| this.end_local_play(this.position_secs, cx)),
            _position_task: position_task,
        }
    }

    pub fn current_track(&self) -> Option<&TidalTrack> {
        self.current_index.and_then(|index| self.queue.get(index))
    }

    pub fn source(&self) -> Option<&PlaybackSource> {
        self.source.as_ref()
    }

    pub fn is_playing(&self) -> bool {
        self.is_playing
    }

    pub fn position_secs(&self) -> f32 {
        self.position_secs
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn stream_info(&self) -> Option<&StreamInfo> {
        self.stream_info.as_ref()
    }

    fn play_index(&mut self, index: usize, cx: &mut Context<Self>) {
        self.start_track(index, true, cx);
    }

    fn start_track(&mut self, index: usize, allows_local: bool, cx: &mut Context<Self>) {
        let Some(track) = self.queue.get(index) else {
            return;
        };
        let track_id = track.id;
        self.end_local_play(self.position_secs, cx).detach();
        self.current_index = Some(index);
        self.play_generation += 1;
        self.position_generation += 1;
        self.position_secs = 0.;
        self.stream_info = None;
        self.pending_stream_info = None;
        self.start_error = None;
        self.is_local_start = false;
        self.resume_position_secs = None;
        self.is_playing = true;
        self.is_starting = true;
        self.is_stopped = false;
        cx.notify();

        let generation = self.play_generation;
        let state = AppState::global(cx);
        let is_normalization_enabled = self.is_normalization_enabled;
        let offline = allows_local.then(|| state.offline.clone());
        let stream_request = state.spawn(resolve_stream(
            state.tidal_client.clone(),
            offline,
            track_id,
            self.quality_ceiling.clone(),
        ));
        self._play_task = Some(cx.spawn(async move |this, cx| {
            let stream = match stream_request
                .await
                .and_then(|result| result.map_err(|e| e.to_string()))
            {
                Ok(stream) => stream,
                Err(message) => {
                    this.update(cx, |this, cx| this.fail_start(track_id, message, cx))
                        .ok();
                    return;
                }
            };
            let norm_gain = match is_normalization_enabled {
                true => stream.norm_gain(),
                false => 1.,
            };
            this.update(cx, |this, cx| {
                if this.play_generation == generation {
                    if !stream.is_local {
                        Library::global(cx).update(cx, Library::mark_reachable);
                    }
                    this.is_local_start = stream.is_local;
                    this.pending_stream_info = Some(stream.stream_info);
                    AppState::global(cx)
                        .audio_commands
                        .play(generation, stream.uri, norm_gain);
                }
            })
            .ok();
        }));
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.end_local_play(self.position_secs, cx).detach();
        self.is_starting = false;
        self.is_local_start = false;
        self.is_playing = false;
        self.is_stopped = true;
        self.stream_info = None;
        self.send_audio_command(cx, |audio_player| audio_player.stop());
        cx.notify();
    }

    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.current_index else {
            return;
        };
        if self.is_stopped {
            self.play_index(index, cx);
            return;
        }
        self.is_playing = !self.is_playing;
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

    pub fn play_next(&mut self, cx: &mut Context<Self>) {
        if let Some(next) = self.next_playable_index(cx) {
            self.play_index(next, cx);
        }
    }

    fn next_playable_index(&self, cx: &App) -> Option<usize> {
        let is_playable = |track: &TidalTrack| queue::is_playable(track, cx);
        queue::next_playable_index(&self.queue, self.current_index?, is_playable)
    }

    fn previous_playable_index(&self, cx: &App) -> Option<usize> {
        let is_playable = |track: &TidalTrack| queue::is_playable(track, cx);
        queue::previous_playable_index(&self.queue, self.current_index?, is_playable)
    }

    pub fn play_previous(&mut self, cx: &mut Context<Self>) {
        if self.current_index.is_none() {
            return;
        }
        match self.previous_playable_index(cx) {
            Some(previous) if self.position_secs <= RESTART_THRESHOLD_SECS => {
                self.play_index(previous, cx)
            }
            _ => self.seek(0., cx),
        }
    }

    pub fn seek(&mut self, position_secs: f32, cx: &mut Context<Self>) {
        if self.current_track().is_none() || self.is_stopped || self.is_starting {
            return;
        }
        self.position_generation += 1;
        self.position_secs = position_secs;
        cx.notify();
        self.send_audio_command(cx, move |audio_player| audio_player.seek(position_secs));
    }

    pub fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        self.volume = volume;
        cx.notify();
        self.send_audio_command(cx, move |audio_player| audio_player.set_volume(volume));
    }

    fn send_audio_command(
        &self,
        cx: &mut Context<Self>,
        command: impl FnOnce(&AudioPlayer) -> Result<(), String> + Send + 'static,
    ) {
        AppState::global(cx).audio_commands.send(command);
    }
}
