mod audio_engine;
mod queue;

use std::time::Duration;

use gpui_kit::*;
use sone_audio::audio::AudioPlayer;
use tidal_client::stream_selection::{compute_norm_gain, resolve_stream_info};
use tidal_client::tidal_api::{StreamInfo, TidalTrack};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::oneshot;

pub use audio_engine::{start_audio_engine, AudioCommandQueue, AudioEvent};
pub use queue::is_video;

use crate::backend::AppState;

const POSITION_POLL_INTERVAL: Duration = Duration::from_millis(500);
const RESTART_THRESHOLD_SECS: f32 = 3.;

pub struct PlaybackSource {
    pub id: String,
    pub name: SharedString,
}

pub struct Player {
    queue: Vec<TidalTrack>,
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
    quality_ceiling: String,
    is_normalization_enabled: bool,
    _play_task: Option<Task<()>>,
    _event_task: Task<()>,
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
            quality_ceiling,
            is_normalization_enabled,
            _play_task: None,
            _event_task: event_task,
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

    pub fn play_queue(
        &mut self,
        queue: Vec<TidalTrack>,
        index: usize,
        source: PlaybackSource,
        cx: &mut Context<Self>,
    ) {
        self.queue = queue;
        self.source = Some(source);
        self.play_index(index, cx);
    }

    pub fn append_to_queue(&mut self, source_id: &str, offset: usize, tracks: &[TidalTrack]) {
        let is_same_source = self
            .source
            .as_ref()
            .is_some_and(|source| source.id == source_id);
        if is_same_source && offset == self.queue.len() {
            self.queue.extend_from_slice(tracks);
        }
    }

    fn play_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(track) = self.queue.get(index) else {
            return;
        };
        let track_id = track.id;
        self.current_index = Some(index);
        self.play_generation += 1;
        self.position_generation += 1;
        self.position_secs = 0.;
        self.stream_info = None;
        self.pending_stream_info = None;
        self.start_error = None;
        self.is_playing = true;
        self.is_starting = true;
        self.is_stopped = false;
        cx.notify();

        let generation = self.play_generation;
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let quality_ceiling = self.quality_ceiling.clone();
        let is_normalization_enabled = self.is_normalization_enabled;
        let stream_request = state.spawn(async move {
            let mut client = client.lock().await;
            resolve_stream_info(&mut client, track_id, &quality_ceiling).await
        });
        self._play_task = Some(cx.spawn(async move |this, cx| {
            let stream_info = match stream_request
                .await
                .and_then(|result| result.map_err(|e| e.to_string()))
            {
                Ok(stream_info) => stream_info,
                Err(message) => {
                    this.update(cx, |this, cx| this.fail_start(track_id, message, cx))
                        .ok();
                    return;
                }
            };
            let uri = audio_engine::build_play_uri(&stream_info);
            let norm_gain = if is_normalization_enabled {
                compute_norm_gain(
                    stream_info
                        .track_replay_gain
                        .or(stream_info.album_replay_gain),
                    stream_info
                        .track_peak_amplitude
                        .or(stream_info.album_peak_amplitude),
                )
            } else {
                1.
            };
            this.update(cx, |this, cx| {
                if this.play_generation == generation {
                    this.pending_stream_info = Some(stream_info);
                    AppState::global(cx)
                        .audio_commands
                        .play(generation, uri, norm_gain);
                }
            })
            .ok();
        }));
    }

    fn finish_start(&mut self, cx: &mut Context<Self>) {
        if let Some(message) = self.start_error.take() {
            log::error!("[playback] audio error while starting: {message}");
            self.stop(cx);
            return;
        }
        self.is_starting = false;
        self.stream_info = self.pending_stream_info.take();
        if self.is_playing {
            self.send_audio_command(cx, |audio_player| audio_player.resume());
        } else {
            self.send_audio_command(cx, |audio_player| audio_player.pause());
        }
        cx.notify();
    }

    fn fail_start(&mut self, track_id: u64, message: String, cx: &mut Context<Self>) {
        log::error!("[playback] track {track_id} did not start: {message}");
        self.stop(cx);
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.is_starting = false;
        self.is_playing = false;
        self.is_stopped = true;
        self.stream_info = None;
        self.send_audio_command(cx, |audio_player| audio_player.stop());
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.queue.clear();
        self.current_index = None;
        self.source = None;
        self.position_secs = 0.;
        self.stop(cx);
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
        if let Some(next) = self.next_playable_index() {
            self.play_index(next, cx);
        }
    }

    fn next_playable_index(&self) -> Option<usize> {
        queue::next_playable_index(&self.queue, self.current_index?)
    }

    fn previous_playable_index(&self) -> Option<usize> {
        queue::previous_playable_index(&self.queue, self.current_index?)
    }

    pub fn play_previous(&mut self, cx: &mut Context<Self>) {
        if self.current_index.is_none() {
            return;
        }
        match self.previous_playable_index() {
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

    fn handle_audio_event(&mut self, event: AudioEvent, cx: &mut Context<Self>) {
        let (name, payload) = match event {
            AudioEvent::PlayStarted { generation, result } => {
                if generation == self.play_generation && self.is_starting {
                    let track_id = self.current_track().map_or(0, |track| track.id);
                    match result {
                        Ok(()) => self.finish_start(cx),
                        Err(message) => self.fail_start(track_id, message, cx),
                    }
                }
                return;
            }
            AudioEvent::Pipeline { name, payload } => (name, payload),
        };
        if self.is_starting {
            if name == "audio-error" && self.pending_stream_info.is_some() {
                self.start_error = Some(payload);
            }
            return;
        }
        match name.as_str() {
            "track-finished" => match self.next_playable_index() {
                Some(next) => self.play_index(next, cx),
                None => self.stop(cx),
            },
            "audio-error" => {
                log::error!("[playback] audio error: {payload}");
                self.stop(cx);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext, TestAppContext};

    use super::Player;
    use crate::backend::AppState;

    #[gpui_kit::test]
    fn clearing_the_player_drops_the_queue_so_another_account_cannot_resume_it(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| cx.set_global(AppState::for_tests()));
        let (_, events) = tokio::sync::mpsc::unbounded_channel();
        let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
        player.update(cx, |player, _| {
            player.queue = vec![serde_json::from_value(
                serde_json::json!({ "id": 1, "title": "Song", "duration": 200 }),
            )
            .unwrap()];
            player.current_index = Some(0);
        });

        player.update(cx, |player, cx| player.clear(cx));

        player.read_with(cx, |player, _| {
            assert!(player.current_track().is_none());
            assert!(player.source().is_none());
            assert!(player.queue.is_empty());
        });
    }
}
