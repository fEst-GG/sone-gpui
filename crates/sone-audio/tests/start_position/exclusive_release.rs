use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sone_audio::local_media::make_local_uri;

use super::seek::EventLog;
use super::{
    assert_started_at, has_rendered_a_second, make_exclusive, make_player, make_player_with,
    poll_positions, render_tracer, POLL_INTERVAL, POLL_TIMEOUT, START_SECS, TEST_LOCK,
    TOLERANCE_SECS,
};

const PAUSE_HOLD: Duration = Duration::from_millis(500);

fn is_open(path: &Path) -> bool {
    std::fs::read_dir("/proc/self/fd")
        .expect("open file descriptors")
        .flatten()
        .any(|entry| std::fs::read_link(entry.path()).is_ok_and(|target| target == path))
}

fn wait_until(timeout: Duration, is_done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while !is_done() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    true
}

fn wait_for_open_output(output: &Path) -> PathBuf {
    assert!(
        wait_until(POLL_TIMEOUT, || output.exists()),
        "the exclusive device was never opened"
    );
    let output = std::fs::canonicalize(output).expect("exclusive output");
    assert!(is_open(&output), "the exclusive device is not open");
    output
}

#[test]
fn turning_exclusive_off_mid_track_closes_the_device_and_keeps_the_track_on_the_normal_output() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let player = make_player();
    let output = make_exclusive(&player, dir.path());
    player
        .play_url(&make_local_uri("1"), Some(START_SECS))
        .expect("play");
    player.pause().expect("pause");
    let output = wait_for_open_output(&output);
    render_tracer::clear();

    player
        .set_exclusive_mode(false, None)
        .expect("exclusive off");

    assert!(
        wait_until(POLL_TIMEOUT, || !is_open(&output)),
        "the exclusive device is still open"
    );
    assert!(
        wait_until(POLL_TIMEOUT, || render_tracer::prerolled_secs()
            .iter()
            .any(|&secs| (secs as f32 - START_SECS).abs() <= TOLERANCE_SECS)),
        "the normal output never prerolled at {START_SECS}s"
    );
    assert!(
        !wait_until(PAUSE_HOLD, || !render_tracer::rendered_secs().is_empty()),
        "a paused track started playing"
    );
    player.resume().expect("resume");
    let positions = poll_positions(&player, has_rendered_a_second);
    player.stop().expect("stop");
    assert_started_at(
        "exclusive off",
        START_SECS,
        &render_tracer::rendered_secs(),
        &positions,
    );
}

#[test]
fn turning_exclusive_off_after_the_track_finished_closes_the_device_without_a_restart() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let events = Arc::new(EventLog::default());
    let player = make_player_with(events.clone());
    let output = make_exclusive(&player, dir.path());
    player
        .play_url(&make_local_uri("1"), Some(START_SECS))
        .expect("play");
    player.resume().expect("resume");
    let output = wait_for_open_output(&output);
    assert!(
        events.wait_for("track-finished", 1),
        "the track never finished"
    );

    player
        .set_exclusive_mode(false, None)
        .expect("exclusive off");

    assert!(
        player.is_finished().expect("finished"),
        "a finished track was restarted"
    );
    assert_eq!(events.count("track-finished"), 1);
    assert!(
        wait_until(POLL_TIMEOUT, || !is_open(&output)),
        "the exclusive device is still open"
    );
}
