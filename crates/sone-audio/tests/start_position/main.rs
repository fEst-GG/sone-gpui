#[cfg(target_os = "linux")]
mod exclusive_release;
mod interruption;
mod media;
mod render_tracer;
mod seek;
mod sources;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sone_audio::audio::AudioPlayer;
use sone_audio::local_media::make_local_uri;
use sone_audio::signal_path::SignalPathTracker;
use sone_audio::EventSink;

const START_SECS: f32 = 13.;
const TOLERANCE_SECS: f32 = 0.5;
const TRACK_SECS: u32 = 20;
const POLL_INTERVAL: Duration = Duration::from_millis(20);
const POLL_TIMEOUT: Duration = Duration::from_secs(15);

static TEST_LOCK: Mutex<()> = Mutex::new(());

struct NullEventSink;

impl EventSink for NullEventSink {
    fn emit_json(&self, _: &str, _: String) {}
}

fn make_player() -> AudioPlayer {
    make_player_with(Arc::new(NullEventSink))
}

fn make_player_with(event_sink: Arc<dyn EventSink>) -> AudioPlayer {
    render_tracer::install();
    let signal_path = Arc::new(SignalPathTracker::new(Arc::clone(&event_sink)));
    AudioPlayer::new(event_sink, signal_path, Default::default())
}

struct Source {
    name: &'static str,
    uri: String,
}

fn make_sources(player: &AudioPlayer, dir: &std::path::Path) -> Vec<Source> {
    let flac = media::encode_ramp_flac(dir, TRACK_SECS);
    player.set_media_opener(Arc::new(sources::MemoryOpener(flac.clone())));
    let mut files = HashMap::from([("/track.flac".to_string(), flac)]);
    let dash = media::encode_dash(dir, TRACK_SECS / 2);
    if let Some(dash) = &dash {
        files.extend(dash.files.clone());
    }
    let base_url = format!("http://127.0.0.1:{}", sources::serve(files));
    let mut list = vec![
        Source {
            name: "downloaded",
            uri: make_local_uri("1"),
        },
        Source {
            name: "progressive",
            uri: format!("{base_url}/track.flac"),
        },
    ];
    if let Some(dash) = &dash {
        list.push(Source {
            name: "dash",
            uri: media::make_dash_uri(dash, &base_url),
        });
    }
    list
}

fn poll_positions(player: &AudioPlayer, is_done: impl Fn() -> bool) -> Vec<f32> {
    let deadline = Instant::now() + POLL_TIMEOUT;
    let mut positions = Vec::new();
    while !is_done() && Instant::now() < deadline {
        positions.push(player.get_position().expect("position"));
        std::thread::sleep(POLL_INTERVAL);
    }
    positions
}

fn has_rendered_a_second() -> bool {
    let rendered_secs = render_tracer::rendered_secs();
    rendered_secs
        .first()
        .zip(rendered_secs.last())
        .is_some_and(|(first_secs, last_secs)| last_secs - first_secs >= 1.)
}

fn assert_started_at(name: &str, start_secs: f32, rendered_secs: &[f64], positions: &[f32]) {
    let first_secs = *rendered_secs
        .first()
        .unwrap_or_else(|| panic!("{name}: nothing rendered"));
    assert!(
        (first_secs as f32 - start_secs).abs() <= TOLERANCE_SECS,
        "{name}: the first rendered audio is at {first_secs:.3}s, not {start_secs}s"
    );
    let lowest_secs = positions.iter().copied().fold(f32::MAX, f32::min);
    assert!(
        lowest_secs >= start_secs - TOLERANCE_SECS,
        "{name}: the position fell to {lowest_secs:.3}s before playing from {start_secs}s"
    );
}

#[test]
fn each_source_starts_at_the_saved_position_without_rendering_its_beginning() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let player = make_player();
    for source in make_sources(&player, dir.path()) {
        render_tracer::clear();
        player
            .play_url(&source.uri, Some(START_SECS))
            .expect("play");
        player.resume().expect("resume");
        let positions = poll_positions(&player, has_rendered_a_second);
        player.stop().expect("stop");
        assert_started_at(
            source.name,
            START_SECS,
            &render_tracer::rendered_secs(),
            &positions,
        );
    }
}

#[test]
fn an_ordinary_start_still_plays_from_the_beginning() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let player = make_player();
    for source in make_sources(&player, dir.path()) {
        render_tracer::clear();
        player.play_url(&source.uri, None).expect("play");
        let positions = poll_positions(&player, has_rendered_a_second);
        player.stop().expect("stop");
        assert_started_at(source.name, 0., &render_tracer::rendered_secs(), &positions);
    }
}

#[test]
fn a_start_paused_before_it_settles_waits_at_the_saved_position() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let player = make_player();
    for source in make_sources(&player, dir.path()) {
        render_tracer::clear();
        player
            .play_url(&source.uri, Some(START_SECS))
            .expect("play");
        player.pause().expect("pause");
        let mut positions = poll_positions(&player, || {
            render_tracer::prerolled_secs()
                .iter()
                .any(|&secs| (secs as f32 - START_SECS).abs() <= TOLERANCE_SECS)
        });
        assert!(
            render_tracer::rendered_secs().is_empty(),
            "{}: a paused start rendered audio",
            source.name
        );
        player.resume().expect("resume");
        positions.extend(poll_positions(&player, has_rendered_a_second));
        player.stop().expect("stop");
        assert_started_at(
            source.name,
            START_SECS,
            &render_tracer::rendered_secs(),
            &positions,
        );
    }
}

#[test]
fn a_seek_before_the_start_settles_moves_the_start() {
    const SEEK_SECS: f32 = 7.;
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let player = make_player();
    for source in make_sources(&player, dir.path()) {
        render_tracer::clear();
        player
            .play_url(&source.uri, Some(START_SECS))
            .expect("play");
        player.seek(SEEK_SECS).expect("seek");
        player.resume().expect("resume");
        let positions = poll_positions(&player, has_rendered_a_second);
        player.stop().expect("stop");
        assert_started_at(
            source.name,
            SEEK_SECS,
            &render_tracer::rendered_secs(),
            &positions,
        );
    }
}

#[cfg(target_os = "linux")]
fn make_exclusive(player: &AudioPlayer, dir: &std::path::Path) -> std::path::PathBuf {
    let flac = media::encode_ramp_flac(dir, TRACK_SECS);
    player.set_media_opener(Arc::new(sources::MemoryOpener(flac)));
    let output = dir.join("exclusive.raw");
    let device = format!("file:FILE={},FORMAT=raw", output.display());
    player
        .set_exclusive_mode(true, Some(device))
        .expect("exclusive");
    player.set_bit_perfect(true).expect("bit-perfect");
    output
}

#[cfg(target_os = "linux")]
#[test]
fn an_exclusive_start_writes_from_the_saved_position() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let player = make_player();
    let output = make_exclusive(&player, dir.path());

    player
        .play_url(&make_local_uri("1"), Some(START_SECS))
        .expect("play");
    player.resume().expect("resume");
    let positions = poll_positions(&player, || {
        std::fs::metadata(&output).is_ok_and(|m| m.len() >= u64::from(media::SAMPLE_RATE) * 4)
    });
    player.stop().expect("stop");

    let bytes = std::fs::read(&output).expect("exclusive output");
    let (frames, _) = bytes.as_chunks::<4>();
    let first_sample = frames
        .iter()
        .map(|frame| i16::from_le_bytes([frame[0], frame[1]]))
        .find(|&sample| sample != 0)
        .expect("audio was written");
    let written_secs = [f64::from(media::decode_ramp_secs(first_sample))];
    assert_started_at("exclusive", START_SECS, &written_secs, &positions);
}
