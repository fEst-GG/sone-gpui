use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use gst::prelude::*;
use gstreamer as gst;

use super::FakeVideoSink;
use crate::video::{is_video_pad, link_video_pad, make_video_decodebin, VideoSink};

const VARIANT_SIZES: [(u32, u32); 3] = [(320, 180), (480, 270), (640, 360)];
const FRAME_RATE: u32 = 25;
const DURATION_SECS: u32 = 10;
const AAC_ENCODERS: [&str; 4] = ["fdkaacenc", "faac", "voaacenc", "avenc_aac"];
const H264_ENCODERS: [&str; 2] = ["openh264enc", "x264enc"];

fn encode_variant(dir: &Path, encoders: Encoders, (width, height): (u32, u32)) {
    let Encoders { video, audio } = encoders;
    std::fs::create_dir_all(dir).unwrap();
    let frame_count = FRAME_RATE * DURATION_SECS;
    let audio_buffer_count = DURATION_SECS * 44_100 / 1024 + 1;
    let pipeline = gst::parse::launch(&format!(
        "hlssink2 name=sink location={dir}/seg%05d.ts playlist-location={dir}/index.m3u8 \
         target-duration=2 playlist-length=0 max-files=0 \
         videotestsrc num-buffers={frame_count} ! \
         video/x-raw,width={width},height={height},framerate={FRAME_RATE}/1 ! \
         {video_options} ! h264parse ! queue ! sink.video \
         audiotestsrc wave=silence num-buffers={audio_buffer_count} samplesperbuffer=1024 ! \
         audio/x-raw,rate=44100,channels=2 ! {audio} ! aacparse ! queue ! sink.audio",
        dir = dir.display(),
        video_options = build_video_encoder_options(video),
    ))
    .unwrap();
    pipeline.set_state(gst::State::Playing).unwrap();
    let message = pipeline.bus().unwrap().timed_pop_filtered(
        gst::ClockTime::from_seconds(60),
        &[gst::MessageType::Eos, gst::MessageType::Error],
    );
    pipeline.set_state(gst::State::Null).unwrap();
    assert!(
        matches!(
            message.as_ref().map(|message| message.type_()),
            Some(gst::MessageType::Eos)
        ),
        "encoding failed: {message:?}"
    );
}

#[derive(Clone, Copy)]
struct Encoders {
    video: &'static str,
    audio: &'static str,
}

fn build_video_encoder_options(encoder: &str) -> String {
    let gop = FRAME_RATE * 2;
    match encoder {
        "x264enc" => format!("x264enc key-int-max={gop} tune=zerolatency speed-preset=ultrafast"),
        _ => format!("{encoder} gop-size={gop}"),
    }
}

fn write_hls_fixture(root: &Path, encoders: Encoders) {
    let mut master = String::from("#EXTM3U\n");
    for (index, size) in VARIANT_SIZES.into_iter().enumerate() {
        encode_variant(&root.join(format!("v{index}")), encoders, size);
        let (width, height) = size;
        master += &format!(
            "#EXT-X-STREAM-INF:BANDWIDTH={},RESOLUTION={width}x{height},\
             CODECS=\"avc1.42c01e,mp4a.40.2\"\nv{index}/index.m3u8\n",
            (index + 1) * 600_000
        );
    }
    std::fs::write(root.join("master.m3u8"), master).unwrap();
}

fn serve_files(root: PathBuf) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let root = root.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(&stream);
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    return;
                }
                let mut header = String::new();
                while reader.read_line(&mut header).is_ok_and(|count| count > 2) {
                    header.clear();
                }
                let path = request_line.split_whitespace().nth(1).unwrap_or("/");
                let body = std::fs::read(root.join(path.trim_start_matches('/')));
                let mut stream = &stream;
                let _ = match body {
                    Ok(body) => stream
                        .write_all(
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            )
                            .as_bytes(),
                        )
                        .and_then(|()| stream.write_all(&body)),
                    Err(_) => stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    ),
                };
            });
        }
    });
    port
}

pub(crate) fn serve_hls_fixture(root: &Path) -> Option<String> {
    gst::init().unwrap();
    let find = |names: &[&'static str]| {
        names
            .iter()
            .copied()
            .find(|name| gst::ElementFactory::find(name).is_some())
    };
    let has_elements = ["hlssink2", "uridecodebin3"]
        .iter()
        .all(|name| gst::ElementFactory::find(name).is_some());
    let encoders = Encoders {
        video: find(&H264_ENCODERS).filter(|_| has_elements)?,
        audio: find(&AAC_ENCODERS)?,
    };
    write_hls_fixture(root, encoders);
    let port = serve_files(root.to_path_buf());
    Some(format!("http://127.0.0.1:{port}/master.m3u8"))
}

fn play_hls_fixture(should_force_low_start: bool) -> Option<(usize, Vec<u32>)> {
    let dir = tempfile::tempdir().unwrap();
    let uri = serve_hls_fixture(dir.path())?;

    let (end_sender, end_receiver) = mpsc::channel();
    let sink = Arc::new(FakeVideoSink {
        end_sender: Mutex::new(Some(end_sender)),
        ..FakeVideoSink::default()
    });
    let pipeline = gst::Pipeline::new();
    let decodebin = make_video_decodebin(&uri).unwrap();
    if should_force_low_start {
        decodebin
            .downcast_ref::<gst::Bin>()
            .unwrap()
            .connect_deep_element_added(|_, _, element| {
                match element.factory().map(|factory| factory.name()).as_deref() {
                    Some("hlsdemux2") => element.set_property("start-bitrate", 1u32),
                    Some("hlsdemux") => element.set_property("connection-speed", 1u32),
                    _ => {}
                }
            });
    }
    let audio_sink = gst::ElementFactory::make("fakesink")
        .property("sync", true)
        .build()
        .unwrap();
    pipeline.add_many([&decodebin, &audio_sink]).unwrap();
    let video_pad_count = Arc::new(AtomicUsize::new(0));
    let pad_count = Arc::clone(&video_pad_count);
    let video_sink: Arc<dyn VideoSink> = sink.clone();
    let pipeline_weak = pipeline.downgrade();
    let audio_pad = audio_sink.static_pad("sink").unwrap();
    decodebin.connect_pad_added(move |_, pad| {
        if is_video_pad(pad) {
            pad_count.fetch_add(1, Ordering::SeqCst);
            link_video_pad(Some(&video_sink), &pipeline_weak, pad);
        } else if !audio_pad.is_linked() {
            let _ = pad.link(&audio_pad);
        }
    });

    pipeline.set_state(gst::State::Playing).unwrap();
    let bus = pipeline.bus().unwrap();
    let deadline = Instant::now() + Duration::from_secs(u64::from(DURATION_SECS) * 4);
    let mut has_ended = false;
    let mut error = None;
    while !has_ended && error.is_none() && Instant::now() < deadline {
        error = bus.timed_pop_filtered(
            gst::ClockTime::from_mseconds(100),
            &[gst::MessageType::Error],
        );
        has_ended = end_receiver.try_recv().is_ok();
    }
    pipeline.set_state(gst::State::Null).unwrap();

    assert!(has_ended, "playback stopped early: {error:?}");
    let widths: Vec<u32> = sink
        .frames
        .lock()
        .unwrap()
        .iter()
        .map(|frame| frame.width)
        .collect();
    Some((video_pad_count.load(Ordering::SeqCst), widths))
}

#[test]
fn an_hls_video_keeps_one_picture_branch_across_variant_switches() {
    let Some((pad_count, widths)) = play_hls_fixture(true) else {
        return;
    };

    let (top_width, _) = VARIANT_SIZES[VARIANT_SIZES.len() - 1];
    assert_eq!(pad_count, 1);
    assert!(widths.contains(&VARIANT_SIZES[0].0), "{widths:?}");
    assert_eq!(widths.last(), Some(&top_width));
    assert!(widths.len() as u32 >= FRAME_RATE * DURATION_SECS / 2);
}

#[test]
fn an_hls_video_starts_on_its_top_variant() {
    let Some((_, widths)) = play_hls_fixture(false) else {
        return;
    };

    let (top_width, _) = VARIANT_SIZES[VARIANT_SIZES.len() - 1];
    assert_eq!(widths.first(), Some(&top_width), "{widths:?}");
}
