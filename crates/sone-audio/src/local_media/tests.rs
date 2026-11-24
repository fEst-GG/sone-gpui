use std::sync::Arc;

use gst::prelude::*;
use gstreamer as gst;

use super::{make_local_uri, LocalMedia, MediaOpener, MediaReader};
use crate::audio::make_stream_decodebin;

struct FakeMedia {
    bytes: Vec<u8>,
    broken_at: Option<u64>,
}

struct FakeReader(Arc<FakeMedia>);

impl MediaReader for FakeReader {
    fn size_bytes(&self) -> u64 {
        self.0.bytes.len() as u64
    }

    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> Result<usize, String> {
        let end = offset + buffer.len() as u64;
        if self.0.broken_at.is_some_and(|position| end > position) {
            return Err("the offline file is damaged".into());
        }
        let rest = &self.0.bytes[(offset as usize).min(self.0.bytes.len())..];
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }
}

struct FakeOpener(Arc<FakeMedia>);

impl MediaOpener for FakeOpener {
    fn open(&self, media_id: &str) -> Result<Box<dyn MediaReader>, String> {
        match media_id {
            "track" => Ok(Box::new(FakeReader(self.0.clone()))),
            _ => Err("no such track".into()),
        }
    }
}

pub(crate) fn make_local_media(bytes: Vec<u8>, broken_at: Option<u64>) -> LocalMedia {
    let local_media = LocalMedia::default();
    local_media.set_opener(Arc::new(FakeOpener(Arc::new(FakeMedia {
        bytes,
        broken_at,
    }))));
    local_media
}

pub(crate) fn encode(encoder: &str) -> Vec<u8> {
    gst::init().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("media");
    let pipeline = gst::parse::launch(&format!(
        "audiotestsrc wave=ticks num-buffers=1000 samplesperbuffer=480 ! \
         audio/x-raw,format=S16LE,rate=48000,channels=2 ! {encoder} ! \
         filesink location={}",
        path.display()
    ))
    .unwrap();
    pipeline.set_state(gst::State::Playing).unwrap();
    assert!(wait_for_end(&pipeline).is_ok());
    pipeline.set_state(gst::State::Null).unwrap();
    std::fs::read(path).unwrap()
}

pub(crate) fn wait_for_end(pipeline: &gst::Element) -> Result<(), String> {
    let message = pipeline.bus().unwrap().timed_pop_filtered(
        gst::ClockTime::from_seconds(20),
        &[gst::MessageType::Eos, gst::MessageType::Error],
    );
    match message.expect("the pipeline ends").view() {
        gst::MessageView::Error(error) => Err(error.error().to_string()),
        _ => Ok(()),
    }
}

struct Playback {
    pipeline: gst::Pipeline,
    sink: gst::Element,
}

impl Playback {
    fn open(local_media: &LocalMedia) -> Self {
        let pipeline = gst::Pipeline::new();
        let uri = make_local_uri("track");
        let decodebin = make_stream_decodebin(&uri, local_media).unwrap();
        let sink = gst::ElementFactory::make("fakesink")
            .property("sync", false)
            .build()
            .unwrap();
        pipeline.add_many([&decodebin, &sink]).unwrap();
        let sink_pad = sink.static_pad("sink").unwrap();
        decodebin.connect_pad_added(move |_, pad| {
            let _ = pad.link(&sink_pad);
        });
        Self { pipeline, sink }
    }

    fn pause(&self) {
        self.pipeline.set_state(gst::State::Paused).unwrap();
        let (result, _, _) = self.pipeline.state(gst::ClockTime::from_seconds(20));
        result.unwrap();
    }

    fn play_to_end(&self) -> Result<(), String> {
        let _ = self.pipeline.set_state(gst::State::Playing);
        wait_for_end(self.pipeline.upcast_ref())
    }

    fn shown_millis(&self) -> u64 {
        let sample = self.sink.property::<gst::Sample>("last-sample");
        sample.buffer().unwrap().pts().unwrap().mseconds()
    }

    fn seek(&self, position_secs: u64) {
        self.pipeline
            .seek_simple(
                gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
                gst::ClockTime::from_seconds(position_secs),
            )
            .unwrap();
        let (result, _, _) = self.pipeline.state(gst::ClockTime::from_seconds(20));
        result.unwrap();
    }

    fn rendered_count(&self) -> u64 {
        let stats = self.sink.property::<gst::Structure>("stats");
        stats.get::<u64>("rendered").unwrap()
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

const ENCODERS: [&str; 2] = [
    "flacenc",
    "audioconvert ! opusenc ! mp4mux fragment-duration=1000 streamable=true",
];

#[test]
fn a_local_track_plays_to_its_end() {
    for encoder in ENCODERS {
        let local_media = make_local_media(encode(encoder), None);
        let playback = Playback::open(&local_media);
        playback.pause();
        let duration = playback
            .pipeline
            .query_duration::<gst::ClockTime>()
            .unwrap();
        assert!(duration.mseconds().abs_diff(10_000) < 100, "{encoder}");

        playback.play_to_end().unwrap();

        assert!(playback.rendered_count() > 100, "{encoder}");
        assert!(playback.shown_millis() > 9_800, "{encoder}");
    }
}

#[test]
fn a_local_track_is_seekable_in_both_directions() {
    for encoder in ENCODERS {
        let local_media = make_local_media(encode(encoder), None);
        let playback = Playback::open(&local_media);
        playback.pause();
        for position_secs in [7, 2, 9, 0] {
            playback.seek(position_secs);
            let shown_millis = playback.shown_millis();
            assert!(
                shown_millis.abs_diff(position_secs * 1000) < 100,
                "{encoder}: {shown_millis} instead of {position_secs} s"
            );
        }
        playback.seek(8);
        playback.play_to_end().unwrap();
    }
}

#[test]
fn a_damaged_local_track_ends_with_an_error() {
    let bytes = encode("flacenc");
    let broken_at = bytes.len() as u64 / 2;
    let local_media = make_local_media(bytes, Some(broken_at));

    let message = Playback::open(&local_media).play_to_end().unwrap_err();

    assert!(message.contains("damaged"), "{message}");
}

#[test]
fn a_track_that_cannot_be_opened_is_refused_before_playback() {
    gst::init().unwrap();
    let local_media = make_local_media(Vec::new(), None);
    for uri in [make_local_uri("other"), make_local_uri("")] {
        assert!(make_stream_decodebin(&uri, &local_media).is_err());
    }
    assert!(make_stream_decodebin(&make_local_uri("track"), &LocalMedia::default()).is_err());
}
