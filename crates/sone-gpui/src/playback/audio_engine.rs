use std::sync::mpsc;
use std::sync::Arc;

use sone_audio::audio::AudioPlayer;
use sone_audio::signal_path::SignalPathTracker;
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

#[derive(Clone)]
pub struct AudioCommandQueue {
    sender: mpsc::Sender<AudioCommand>,
    events: UnboundedSender<AudioEvent>,
}

impl AudioCommandQueue {
    #[cfg(test)]
    pub fn for_tests() -> Self {
        let (sender, _) = mpsc::channel();
        let (events, _) = unbounded_channel();
        Self { sender, events }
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
        Self { sender, events }
    }

    pub fn play(&self, generation: u64, uri: String, norm_gain: f64) {
        let events = self.events.clone();
        self.send(move |audio_player| {
            let result = audio_player
                .set_normalization_gain(norm_gain)
                .and_then(|()| audio_player.play_url(&uri, None));
            let _ = events.send(AudioEvent::PlayStarted {
                generation,
                result: result.clone(),
            });
            result
        });
    }

    pub fn query_position(&self, reply: oneshot::Sender<Result<f32, String>>) {
        self.send(move |audio_player| {
            let _ = reply.send(audio_player.get_position());
            Ok(())
        });
    }

    pub fn send(&self, command: impl FnOnce(&AudioPlayer) -> Result<(), String> + Send + 'static) {
        if self.sender.send(Box::new(command)).is_err() {
            log::error!("[playback] the audio command thread is gone");
        }
    }
}

pub struct AudioEngine {
    pub audio_player: Arc<AudioPlayer>,
    pub commands: AudioCommandQueue,
    pub events: UnboundedReceiver<AudioEvent>,
}

pub fn start_audio_engine(proxy_settings: ProxySettings) -> AudioEngine {
    let (sender, events) = unbounded_channel();
    let event_sink: Arc<dyn EventSink> = Arc::new(ChannelEventSink::new(sender.clone()));
    let signal_path = Arc::new(SignalPathTracker::new(Arc::clone(&event_sink)));
    let audio_player = Arc::new(AudioPlayer::new(event_sink, signal_path, proxy_settings));
    AudioEngine {
        commands: AudioCommandQueue::start(Arc::clone(&audio_player), sender),
        audio_player,
        events,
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
