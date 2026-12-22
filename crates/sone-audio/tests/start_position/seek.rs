use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use sone_audio::local_media::make_local_uri;
use sone_audio::EventSink;

use super::{
    has_rendered_a_second, make_player, make_player_with, make_sources, media, poll_positions,
    render_tracer, sources, POLL_TIMEOUT, START_SECS, TEST_LOCK, TOLERANCE_SECS, TRACK_SECS,
};

const SEEK_SECS: f32 = 4.;

#[derive(Default)]
pub(super) struct EventLog(Mutex<Vec<(String, String)>>);

impl EventSink for EventLog {
    fn emit_json(&self, name: &str, payload: String) {
        self.0.lock().unwrap().push((name.to_string(), payload));
    }
}

impl EventLog {
    pub(super) fn count(&self, name: &str) -> usize {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(event, _)| event == name)
            .count()
    }

    pub(super) fn payloads(&self, name: &str) -> Vec<String> {
        let events = self.0.lock().unwrap();
        events
            .iter()
            .filter(|(event, _)| event == name)
            .map(|(_, payload)| payload.clone())
            .collect()
    }

    pub(super) fn wait_for(&self, name: &str, count: usize) -> bool {
        let deadline = Instant::now() + POLL_TIMEOUT;
        while self.count(name) < count && Instant::now() < deadline {
            std::thread::yield_now();
        }
        self.count(name) >= count
    }
}

fn has_rendered_near(secs: f32) -> bool {
    render_tracer::rendered_secs()
        .iter()
        .any(|&rendered_secs| (rendered_secs as f32 - secs).abs() <= TOLERANCE_SECS)
}

#[test]
fn a_settled_restored_start_seeks_like_any_other() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let player = make_player();
    for source in make_sources(&player, dir.path()) {
        render_tracer::clear();
        player
            .play_url(&source.uri, Some(START_SECS))
            .expect("play");
        player.resume().expect("resume");
        poll_positions(&player, has_rendered_a_second);
        player.seek(SEEK_SECS).expect("seek");
        render_tracer::clear();
        poll_positions(&player, || has_rendered_near(SEEK_SECS + 1.));
        let rendered_secs = render_tracer::rendered_secs();
        let position_secs = player.get_position().expect("position");
        player.stop().expect("stop");
        let first_secs = rendered_secs.first().copied().unwrap_or(f64::NAN) as f32;
        assert!(
            (first_secs - SEEK_SECS).abs() <= TOLERANCE_SECS,
            "{}: after the seek the first rendered audio is at {first_secs:.3}s",
            source.name
        );
        assert!(
            (position_secs - SEEK_SECS - 1.).abs() <= 2. * TOLERANCE_SECS,
            "{}: the position is {position_secs:.3}s after playing on from {SEEK_SECS}s",
            source.name
        );
    }
}

#[test]
fn a_seek_on_a_stream_whose_urls_expired_reports_the_error() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let events = Arc::new(EventLog::default());
    let player = make_player_with(events.clone());
    let mut files = HashMap::from([(
        "/track.flac".to_string(),
        media::encode_ramp_flac(dir.path(), TRACK_SECS),
    )]);
    let dash = media::encode_dash(dir.path(), TRACK_SECS / 2);
    if let Some(dash) = &dash {
        files.extend(dash.files.clone());
    }
    let is_expired = Arc::new(AtomicBool::new(false));
    let base_url = format!(
        "http://127.0.0.1:{}",
        sources::serve_until(files, Arc::clone(&is_expired))
    );
    let mut uris = vec![("progressive", format!("{base_url}/track.flac"))];
    if let Some(dash) = &dash {
        uris.push(("dash", media::make_dash_uri(dash, &base_url)));
    }
    for (name, uri) in uris {
        is_expired.store(false, Ordering::Release);
        let error_count = events.count("audio-error");
        render_tracer::clear();
        player.play_url(&uri, Some(START_SECS)).expect("play");
        player.resume().expect("resume");
        poll_positions(&player, has_rendered_a_second);
        player.pause().expect("pause");
        is_expired.store(true, Ordering::Release);

        player.seek(SEEK_SECS).expect("seek");
        player.resume().expect("resume");

        let is_reported = events.wait_for("audio-error", error_count + 1);
        player.stop().expect("stop");
        assert!(is_reported, "{name}: the expired stream failed silently");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn an_exclusive_track_sought_back_from_its_end_finishes_again() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let events = Arc::new(EventLog::default());
    let player = make_player_with(events.clone());
    let output = super::make_exclusive(&player, dir.path());
    player
        .play_url(&make_local_uri("1"), Some(START_SECS))
        .expect("play");
    player.resume().expect("resume");
    assert!(
        events.wait_for("track-finished", 1),
        "the track never finished"
    );
    let written_len = std::fs::metadata(&output).expect("output").len() as usize;

    player.seek(SEEK_SECS).expect("seek");

    let is_finished = events.wait_for("track-finished", 2);
    let bytes = std::fs::read(&output).expect("exclusive output");
    player.stop().expect("stop");
    assert!(
        is_finished,
        "the track sought back from its end never finished"
    );
    let (frames, _) = bytes[written_len..].as_chunks::<4>();
    let has_written_seek = frames.iter().any(|frame| {
        let secs = media::decode_ramp_secs(i16::from_le_bytes([frame[0], frame[1]]));
        (secs - SEEK_SECS).abs() <= TOLERANCE_SECS
    });
    assert!(
        has_written_seek,
        "nothing from {SEEK_SECS}s was written after the seek"
    );
}
