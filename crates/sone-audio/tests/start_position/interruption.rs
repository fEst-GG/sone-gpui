use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use super::seek::EventLog;
use super::{
    make_player_with, make_sources, media, poll_positions, render_tracer, sources, Source,
    TEST_LOCK, TRACK_SECS,
};

const CUT_SECS: u32 = 8;
const CUT_START_SECS: f32 = 5.;

fn cut_dash(dash: &media::DashStream, kept_segment_count: u32) -> HashMap<String, Vec<u8>> {
    let mut files = dash.files.clone();
    for number in kept_segment_count + 1..=TRACK_SECS / 2 {
        files.remove(&format!("/{number}.mp4"));
    }
    files
}

fn make_cut_sources(dir: &Path) -> Vec<Source> {
    let mut flac = media::encode_ramp_flac(dir, TRACK_SECS);
    flac.truncate(flac.len() * CUT_SECS as usize / TRACK_SECS as usize);
    let mut files = HashMap::from([("/track.flac".to_string(), flac)]);
    let dash = media::encode_dash(dir, TRACK_SECS / 2);
    if let Some(dash) = &dash {
        files.extend(cut_dash(dash, CUT_SECS / 2));
    }
    let port = sources::serve_behind_failing_proxy(files);
    let base_url = format!("http://127.0.0.1:{port}");
    let mut list = vec![Source {
        name: "progressive",
        uri: format!("{base_url}/track.flac"),
    }];
    if let Some(dash) = &dash {
        list.push(Source {
            name: "dash",
            uri: media::make_dash_uri(dash, &base_url),
        });
    }
    list
}

fn has_ended(events: &EventLog) -> bool {
    ["track-finished", "track-advanced", "audio-error"]
        .iter()
        .any(|name| events.count(name) > 0)
}

fn assert_interrupted(name: &str, events: &EventLog) {
    let errors = events.payloads("audio-error");
    assert!(
        matches!(errors.as_slice(), [payload] if payload.contains(r#""cause":"ended_early""#)),
        "{name}: the interruption was reported as {errors:?}"
    );
    for event in ["track-finished", "track-advanced"] {
        assert_eq!(events.count(event), 0, "{name}: {event} was reported");
    }
}

#[test]
fn a_stream_cut_short_is_an_error_and_not_the_end_of_the_track() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    for source in make_cut_sources(dir.path()) {
        let events = Arc::new(EventLog::default());
        let player = make_player_with(events.clone());
        let next_uri = make_sources(&player, dir.path()).remove(0).uri;
        player
            .play_url(&source.uri, Some(CUT_START_SECS))
            .expect("play");
        player.resume().expect("resume");
        player
            .set_next_track(next_uri, 1., 2, "next".into(), 0., 1., false)
            .expect("next track");
        poll_positions(&player, || has_ended(&events));
        player.stop().expect("stop");
        assert_interrupted(source.name, &events);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn an_exclusive_stream_cut_short_is_an_error_and_not_the_end_of_the_track() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    for source in make_cut_sources(dir.path()) {
        let events = Arc::new(EventLog::default());
        let player = make_player_with(events.clone());
        super::make_exclusive(&player, dir.path());
        player
            .play_url(&source.uri, Some(CUT_START_SECS))
            .expect("play");
        player.resume().expect("resume");
        poll_positions(&player, || has_ended(&events));
        player.stop().expect("stop");
        assert_interrupted(source.name, &events);
    }
}

#[test]
fn a_track_sought_close_to_its_end_finishes_once() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let events = Arc::new(EventLog::default());
    let player = make_player_with(events.clone());
    for source in make_sources(&player, dir.path()) {
        for secs_left in [2., 0.2, 0.01] {
            let finished_count = events.count("track-finished");
            render_tracer::clear();
            player.play_url(&source.uri, None).expect("play");
            poll_positions(&player, || !render_tracer::rendered_secs().is_empty());
            player.seek(TRACK_SECS as f32 - secs_left).expect("seek");
            let is_finished = events.wait_for("track-finished", finished_count + 1);
            player.stop().expect("stop");
            assert!(
                is_finished,
                "{}: a seek to {secs_left}s before the end never finished",
                source.name
            );
            assert_eq!(events.count("track-finished"), finished_count + 1);
            assert_eq!(events.payloads("audio-error"), Vec::<String>::new());
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn an_exclusive_track_sought_close_to_its_end_finishes_once_per_seek() {
    const SEEK_COUNT: usize = 40;
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let events = Arc::new(EventLog::default());
    let player = make_player_with(events.clone());
    super::make_exclusive(&player, dir.path());
    for source in make_sources(&player, dir.path()) {
        let finished_count = events.count("track-finished");
        player.play_url(&source.uri, None).expect("play");
        assert!(events.wait_for("track-finished", finished_count + 1));
        for seek in 1..=SEEK_COUNT {
            player.seek(TRACK_SECS as f32 - 0.2).expect("seek");
            assert!(
                events.wait_for("track-finished", finished_count + 1 + seek),
                "{}: seek {seek} never finished",
                source.name
            );
        }
        player.stop().expect("stop");
        assert_eq!(
            events.count("track-finished"),
            finished_count + 1 + SEEK_COUNT
        );
        assert_eq!(events.payloads("audio-error"), Vec::<String>::new());
    }
}

#[test]
fn a_refused_segment_is_reported_as_a_network_error() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let Some(dash) = media::encode_dash(dir.path(), TRACK_SECS / 2) else {
        return;
    };
    let port = sources::serve(cut_dash(&dash, CUT_SECS / 2));
    let uri = media::make_dash_uri(&dash, &format!("http://127.0.0.1:{port}"));
    let events = Arc::new(EventLog::default());
    let player = make_player_with(events.clone());
    player.play_url(&uri, Some(CUT_START_SECS)).expect("play");
    player.resume().expect("resume");
    let is_reported = events.wait_for("audio-error", 1);
    player.stop().expect("stop");

    let errors = events.payloads("audio-error");
    assert!(
        is_reported && errors[0].contains(r#""cause":"network""#),
        "{errors:?}"
    );
}
