use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use sone_audio::audio::AudioPlayer;
use sone_audio::pipeline_probe::PipelineProbe;
use sone_audio::signal_path::SignalPathTracker;
use sone_audio::video::VideoSink;
use sone_audio::EventSink;
use sone_net::ProxySettings;
use tidal_client::tidal_api::StreamInfo;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

#[derive(Debug, PartialEq)]
pub enum AudioEvent {
    Pipeline {
        name: String,
        payload: String,
    },
    PlayStarted {
        generation: u64,
        result: Result<(), String>,
    },
    CommandFailed {
        message: String,
    },
}

type AudioCommand = Box<dyn FnOnce(&AudioPlayer) -> Result<(), String> + Send>;

pub struct ChannelEventSink {
    sender: UnboundedSender<AudioEvent>,
}

impl ChannelEventSink {
    pub fn new(sender: UnboundedSender<AudioEvent>) -> Self {
        Self { sender }
    }
}

impl EventSink for ChannelEventSink {
    fn emit_json(&self, event: &str, payload: String) {
        let _ = self.sender.send(AudioEvent::Pipeline {
            name: event.to_string(),
            payload,
        });
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AudioCall {
    Play {
        uri: String,
        start_secs: Option<f32>,
    },
    PlayVideo {
        uri: String,
    },
    Stop,
    SetNext {
        track_id: u64,
        qid: String,
        uri: String,
        norm_gain: f64,
    },
    ClearNext,
    SetNormalizationGain {
        gain: f64,
    },
    SetGapless {
        is_enabled: bool,
    },
    SetExclusive {
        is_enabled: bool,
        device: Option<String>,
    },
    SetBitPerfect {
        is_enabled: bool,
    },
    SetDacPreRoll {
        pre_roll_millis: u32,
    },
    SetVolume {
        volume: f32,
    },
    SetProxy {
        is_enabled: bool,
        host: String,
        port: u16,
    },
}

trait PlayTarget {
    fn set_normalization_gain(&self, gain: f64) -> Result<(), String>;
    fn play_url(&self, uri: &str, start_secs: Option<f32>) -> Result<(), String>;
}

impl PlayTarget for AudioPlayer {
    fn set_normalization_gain(&self, gain: f64) -> Result<(), String> {
        AudioPlayer::set_normalization_gain(self, gain)
    }

    fn play_url(&self, uri: &str, start_secs: Option<f32>) -> Result<(), String> {
        AudioPlayer::play_url(self, uri, start_secs)
    }
}

struct RecordingTarget(Arc<Mutex<Vec<AudioCall>>>);

impl PlayTarget for RecordingTarget {
    fn set_normalization_gain(&self, _: f64) -> Result<(), String> {
        Ok(())
    }

    fn play_url(&self, uri: &str, start_secs: Option<f32>) -> Result<(), String> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(AudioCall::Play {
                uri: uri.to_string(),
                start_secs,
            });
        Ok(())
    }
}

struct PlayJob {
    latest_generation: Arc<AtomicU64>,
    events: UnboundedSender<AudioEvent>,
    generation: u64,
    uri: String,
    norm_gain: f64,
    start_secs: Option<f32>,
}

impl PlayJob {
    fn run(self, target: &impl PlayTarget) -> Result<(), String> {
        if self.latest_generation.load(Ordering::SeqCst) != self.generation {
            return Ok(());
        }
        let result = target
            .set_normalization_gain(self.norm_gain)
            .and_then(|()| target.play_url(&self.uri, self.start_secs));
        let _ = self.events.send(AudioEvent::PlayStarted {
            generation: self.generation,
            result: result.clone(),
        });
        result
    }
}

pub struct NextTrack {
    pub uri: String,
    pub norm_gain: f64,
    pub track_id: u64,
    pub qid: String,
    pub replay_gain: f64,
    pub peak_amplitude: f64,
    pub is_dash: bool,
}

#[derive(Clone)]
pub struct AudioCommandQueue {
    sender: mpsc::Sender<AudioCommand>,
    events: UnboundedSender<AudioEvent>,
    latest_generation: Arc<AtomicU64>,
    recorded: Option<Arc<Mutex<Vec<AudioCall>>>>,
}

impl AudioCommandQueue {
    #[cfg(test)]
    pub fn for_tests() -> Self {
        let (sender, _) = mpsc::channel();
        let (events, _) = unbounded_channel();
        Self {
            sender,
            events,
            latest_generation: Arc::default(),
            recorded: Some(Arc::default()),
        }
    }

    #[cfg(test)]
    pub fn calls(&self) -> Vec<AudioCall> {
        self.recorded
            .as_ref()
            .map(|calls| calls.lock().unwrap().clone())
            .unwrap_or_default()
    }

    fn record(&self, call: AudioCall) -> bool {
        let Some(calls) = &self.recorded else {
            return false;
        };
        calls.lock().unwrap_or_else(|e| e.into_inner()).push(call);
        true
    }

    pub fn supersede(&self, generation: u64) {
        self.latest_generation.store(generation, Ordering::SeqCst);
    }

    pub fn stop(&self) {
        if !self.record(AudioCall::Stop) {
            self.send(|audio_player| audio_player.stop());
        }
    }

    pub fn clear_next(&self) {
        if !self.record(AudioCall::ClearNext) {
            self.send(|audio_player| audio_player.clear_next_track());
        }
    }

    pub fn set_normalization_gain(&self, gain: f64) {
        if !self.record(AudioCall::SetNormalizationGain { gain }) {
            self.send(move |audio_player| audio_player.set_normalization_gain(gain));
        }
    }

    pub fn set_gapless(&self, is_enabled: bool) {
        if !self.record(AudioCall::SetGapless { is_enabled }) {
            self.send_reported(move |audio_player| audio_player.set_gapless(is_enabled));
        }
    }

    pub fn set_exclusive(&self, is_enabled: bool, device: Option<String>) {
        if !self.record(AudioCall::SetExclusive {
            is_enabled,
            device: device.clone(),
        }) {
            self.send_reported(move |audio_player| {
                audio_player.set_exclusive_mode(is_enabled, device)
            });
        }
    }

    pub fn set_bit_perfect(&self, is_enabled: bool) {
        if !self.record(AudioCall::SetBitPerfect { is_enabled }) {
            self.send_reported(move |audio_player| audio_player.set_bit_perfect(is_enabled));
        }
    }

    pub fn set_dac_pre_roll(&self, pre_roll_millis: u32) {
        if !self.record(AudioCall::SetDacPreRoll { pre_roll_millis }) {
            self.send(move |audio_player| {
                audio_player.set_dac_pre_roll(Duration::from_millis(pre_roll_millis.into()));
                Ok(())
            });
        }
    }

    pub fn set_proxy(&self, proxy: &ProxySettings) {
        let call = AudioCall::SetProxy {
            is_enabled: proxy.enabled,
            host: proxy.host.clone(),
            port: proxy.port,
        };
        if !self.record(call) {
            let proxy = proxy.clone();
            self.send(move |audio_player| {
                audio_player.set_proxy_settings(proxy);
                Ok(())
            });
        }
    }

    pub fn set_volume(&self, volume: f32) {
        if !self.record(AudioCall::SetVolume { volume }) {
            self.send(move |audio_player| audio_player.set_volume(volume));
        }
    }

    pub fn set_next(&self, next: NextTrack) {
        let call = AudioCall::SetNext {
            track_id: next.track_id,
            qid: next.qid.clone(),
            uri: next.uri.clone(),
            norm_gain: next.norm_gain,
        };
        if self.record(call) {
            return;
        }
        self.send(move |audio_player| {
            audio_player.set_next_track(
                next.uri,
                next.norm_gain,
                next.track_id,
                next.qid,
                next.replay_gain,
                next.peak_amplitude,
                next.is_dash,
            )
        });
    }

    pub fn start(audio_player: Arc<AudioPlayer>, events: UnboundedSender<AudioEvent>) -> Self {
        let (sender, receiver) = mpsc::channel::<AudioCommand>();
        let spawn_result = std::thread::Builder::new()
            .name("sone-audio-commands".into())
            .spawn(move || {
                for command in receiver {
                    if let Err(message) = command(&audio_player) {
                        log::warn!("[playback] audio command failed: {message}");
                    }
                }
            });
        if let Err(e) = spawn_result {
            log::error!("[playback] the audio command thread did not start: {e}");
        }
        Self {
            sender,
            events,
            latest_generation: Arc::default(),
            recorded: None,
        }
    }

    pub fn play(&self, generation: u64, uri: String, norm_gain: f64, start_secs: Option<f32>) {
        let job = PlayJob {
            latest_generation: Arc::clone(&self.latest_generation),
            events: self.events.clone(),
            generation,
            uri,
            norm_gain,
            start_secs,
        };
        match &self.recorded {
            Some(calls) => {
                let _ = job.run(&RecordingTarget(Arc::clone(calls)));
            }
            None => self.send(move |audio_player| job.run(audio_player)),
        }
    }

    pub fn play_video(
        &self,
        uri: String,
        sink: Arc<dyn VideoSink>,
        reply: oneshot::Sender<Result<(), String>>,
    ) {
        if self.record(AudioCall::PlayVideo { uri: uri.clone() }) {
            let _ = reply.send(Ok(()));
            return;
        }
        self.send(move |audio_player| {
            let result = audio_player
                .set_normalization_gain(1.)
                .and_then(|()| audio_player.play_video(&uri, sink));
            let _ = reply.send(result.clone());
            result
        });
    }

    pub fn query_position(&self, reply: oneshot::Sender<Result<f32, String>>) {
        self.send(move |audio_player| {
            let _ = reply.send(audio_player.get_position());
            Ok(())
        });
    }

    fn send_reported(
        &self,
        command: impl FnOnce(&AudioPlayer) -> Result<(), String> + Send + 'static,
    ) {
        let events = self.events.clone();
        self.send(move |audio_player| report_failure(&events, command(audio_player)));
    }

    pub fn send(&self, command: impl FnOnce(&AudioPlayer) -> Result<(), String> + Send + 'static) {
        if self.sender.send(Box::new(command)).is_err() {
            log::error!("[playback] the audio command thread is gone");
        }
    }
}

pub(super) fn report_failure(
    events: &UnboundedSender<AudioEvent>,
    result: Result<(), String>,
) -> Result<(), String> {
    if let Err(message) = &result {
        let _ = events.send(AudioEvent::CommandFailed {
            message: message.clone(),
        });
    }
    result
}

pub struct AudioEngine {
    pub audio_player: Arc<AudioPlayer>,
    pub commands: AudioCommandQueue,
    pub events: UnboundedReceiver<AudioEvent>,
    pub refresh_signal_path: Arc<dyn Fn() -> sone_audio::signal_path::SignalPath + Send + Sync>,
}

pub fn start_audio_engine(proxy_settings: ProxySettings) -> AudioEngine {
    let (sender, events) = unbounded_channel();
    let event_sink: Arc<dyn EventSink> = Arc::new(ChannelEventSink::new(sender.clone()));
    let signal_path = Arc::new(SignalPathTracker::new(Arc::clone(&event_sink)));
    let audio_player = Arc::new(AudioPlayer::new(
        event_sink,
        Arc::clone(&signal_path),
        proxy_settings,
    ));
    let probe = PipelineProbe::new(Arc::clone(&signal_path), Arc::clone(&audio_player));
    AudioEngine {
        commands: AudioCommandQueue::start(Arc::clone(&audio_player), sender),
        audio_player,
        events,
        refresh_signal_path: Arc::new(move || {
            probe.refresh();
            signal_path.snapshot()
        }),
    }
}

pub fn build_play_uri(stream_info: &StreamInfo) -> String {
    use base64::Engine;
    match &stream_info.manifest {
        Some(manifest) => format!(
            "data:application/dash+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(manifest.as_bytes())
        ),
        None => stream_info.url.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::{build_play_uri, AudioEvent, ChannelEventSink};
    use sone_audio::EventSink;
    use tidal_client::tidal_api::StreamInfo;

    fn make_stream_info(manifest: Option<&str>) -> StreamInfo {
        serde_json::from_value(serde_json::json!({
            "url": "https://cdn.example/track.flac",
            "manifest": manifest,
        }))
        .unwrap()
    }

    #[test]
    fn a_bts_stream_plays_its_url() {
        assert_eq!(
            build_play_uri(&make_stream_info(None)),
            "https://cdn.example/track.flac"
        );
    }

    #[test]
    fn a_dash_stream_plays_its_manifest_as_a_data_uri() {
        assert_eq!(
            build_play_uri(&make_stream_info(Some("<MPD/>"))),
            "data:application/dash+xml;base64,PE1QRC8+"
        );
    }

    #[test]
    fn emitted_events_arrive_on_the_channel_in_order() {
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let sink = ChannelEventSink::new(sender);
        sink.emit_json("track-finished", "null".into());
        sink.emit_json("audio-error", "{}".into());
        assert_eq!(
            receiver.try_recv().unwrap(),
            AudioEvent::Pipeline {
                name: "track-finished".into(),
                payload: "null".into(),
            }
        );
        assert_eq!(
            receiver.try_recv().unwrap(),
            AudioEvent::Pipeline {
                name: "audio-error".into(),
                payload: "{}".into(),
            }
        );
    }
}
