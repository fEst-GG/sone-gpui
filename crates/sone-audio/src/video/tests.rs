pub(crate) mod hls;

use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use gst::prelude::*;
use gstreamer as gst;

use super::{copy_pixels, is_video_pad, link_video_pad, VideoFrame, VideoSink};
use crate::audio::AudioPlayer;
use crate::signal_path::SignalPathTracker;
use crate::EventSink;

const WIDTH: usize = 64;
const HEIGHT: usize = 36;
const FRAME_COUNT: usize = 6;

#[derive(Default)]
pub(crate) struct FakeVideoSink {
    frames: Mutex<Vec<VideoFrame>>,
    end_sender: Mutex<Option<mpsc::Sender<()>>>,
}

impl VideoSink for FakeVideoSink {
    fn on_frame(&self, frame: VideoFrame) {
        self.frames.lock().unwrap().push(frame);
    }

    fn on_end_of_stream(&self) {
        if let Some(sender) = self.end_sender.lock().unwrap().take() {
            let _ = sender.send(());
        }
    }
}

fn encode_red_webm(path: &std::path::Path) {
    let pipeline = gst::parse::launch(&format!(
        "videotestsrc pattern=red num-buffers={FRAME_COUNT} ! \
         video/x-raw,width={WIDTH},height={HEIGHT},framerate=30/1 ! \
         vp8enc ! webmmux ! filesink location={}",
        path.display()
    ))
    .unwrap();
    pipeline.set_state(gst::State::Playing).unwrap();
    let message = pipeline.bus().unwrap().timed_pop_filtered(
        gst::ClockTime::from_seconds(20),
        &[gst::MessageType::Eos, gst::MessageType::Error],
    );
    assert!(matches!(
        message.map(|message| message.type_()),
        Some(gst::MessageType::Eos)
    ));
    pipeline.set_state(gst::State::Null).unwrap();
}

#[test]
fn a_decoded_video_pad_delivers_bgra_frames_until_the_end() {
    gst::init().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("video.webm");
    encode_red_webm(&path);
    let (end_sender, end_receiver) = mpsc::channel();
    let sink = Arc::new(FakeVideoSink {
        end_sender: Mutex::new(Some(end_sender)),
        ..FakeVideoSink::default()
    });
    let pipeline = gst::Pipeline::new();
    let decodebin = gst::ElementFactory::make("uridecodebin")
        .property("uri", format!("file://{}", path.display()))
        .build()
        .unwrap();
    pipeline.add(&decodebin).unwrap();
    let video_sink: Arc<dyn VideoSink> = sink.clone();
    let pipeline_weak = pipeline.downgrade();
    decodebin.connect_pad_added(move |_, pad| {
        assert!(is_video_pad(pad));
        link_video_pad(Some(&video_sink), &pipeline_weak, pad);
    });

    pipeline.set_state(gst::State::Playing).unwrap();
    let has_ended = end_receiver.recv_timeout(Duration::from_secs(20)).is_ok();
    pipeline.set_state(gst::State::Null).unwrap();

    assert!(has_ended);
    let frames = sink.frames.lock().unwrap();
    assert!(!frames.is_empty());
    for frame in frames.iter() {
        assert_eq!(
            (frame.width as usize, frame.height as usize),
            (WIDTH, HEIGHT)
        );
        assert_eq!(frame.bgra.len(), WIDTH * HEIGHT * 4);
        let [blue, green, red, alpha] = frame.bgra[..4] else {
            unreachable!()
        };
        assert!(red > 200 && green < 60 && blue < 60 && alpha == 255);
    }
}

#[test]
fn a_frame_takes_its_pixels_and_needs_all_of_them() {
    let data = [1, 2, 3, 4, 5, 6, 7, 8, 0, 0];
    assert_eq!(copy_pixels(&data, 1, 2), Some(data[..8].to_vec()));
    assert_eq!(copy_pixels(&data[..6], 1, 2), None);
}

struct NullEventSink;

impl EventSink for NullEventSink {
    fn emit_json(&self, _: &str, _: String) {}
}

#[test]
fn a_video_is_refused_when_its_segments_would_bypass_the_proxy() {
    gst::init().unwrap();
    let event_sink: Arc<dyn EventSink> = Arc::new(NullEventSink);
    let proxy = sone_net::ProxySettings {
        enabled: true,
        host: "127.0.0.1".into(),
        port: 9,
        ..Default::default()
    };
    let audio_player = AudioPlayer::new(
        Arc::clone(&event_sink),
        Arc::new(SignalPathTracker::new(event_sink)),
        proxy,
    );

    let result = audio_player.play_video(
        "https://video.invalid/master.m3u8",
        Arc::new(FakeVideoSink::default()),
    );

    assert!(result.is_err_and(|message| message.contains("proxy")));
}
