use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

use gst::prelude::*;
use gstreamer as gst;

use super::{AudioCommand, PendingStart, PlaybackBackend};
use crate::video::VideoSink;
use crate::EventSink;

// A rebuild that seeks to the very end can be refused, and the track then
// plays again from its start.
const END_MARGIN_SECS: f32 = 0.25;

pub(super) fn clamp_before_end(position_secs: f32, duration_secs: Option<f32>) -> f32 {
    duration_secs.map_or(position_secs, |duration_secs| {
        position_secs.min((duration_secs - END_MARGIN_SECS).max(0.))
    })
}

pub(super) fn read_position_secs(
    pending_start: Option<&PendingStart>,
    backend: Option<&PlaybackBackend>,
    frames_written: &AtomicU64,
    sample_rate: &AtomicU32,
) -> f32 {
    match (pending_start, backend) {
        (Some(start), _) => start.position_secs,
        (None, Some(PlaybackBackend::Normal { pipeline, .. })) => pipeline
            .query_position::<gst::ClockTime>()
            // 2b (C2): under concat (adjust-base=true) query_position
            // re-bases per track, so it is already B-relative — no
            // offset subtraction needed.
            .map(|pos| pos.nseconds() as f32 / 1_000_000_000.0)
            .unwrap_or(0.0),
        (None, Some(PlaybackBackend::DirectAlsa { .. })) => {
            let frames = frames_written.load(Ordering::Relaxed);
            let rate = sample_rate.load(Ordering::Relaxed);
            if rate > 0 {
                frames as f32 / rate as f32
            } else {
                0.0
            }
        }
        (None, None) => 0.0,
    }
}

pub(super) fn is_playback_paused(
    pending_start: Option<&PendingStart>,
    backend: Option<&PlaybackBackend>,
    pause_flag: &AtomicBool,
) -> bool {
    match (pending_start, backend) {
        (Some(start), _) => !start.is_playing,
        (None, Some(PlaybackBackend::Normal { pipeline, .. })) => {
            // `current_state` alone would read a pipeline still prerolling
            // toward PLAYING as paused.
            let (_, cur, pending) = pipeline.state(gst::ClockTime::ZERO);
            cur == gst::State::Paused && pending == gst::State::VoidPending
        }
        (None, Some(PlaybackBackend::DirectAlsa { .. })) => pause_flag.load(Ordering::Acquire),
        (None, None) => false,
    }
}

pub(super) fn queue_restart(
    mut on_command: impl FnMut(AudioCommand),
    uri: String,
    video_sink: Option<Arc<dyn VideoSink>>,
    position_secs: f32,
    is_paused: bool,
    event_sink: Arc<dyn EventSink>,
    reason: &'static str,
) {
    log::info!("[audio] {reason}: restarting the track at {position_secs:.1}s");
    let (reply_tx, reply_rx) = mpsc::channel::<Result<(), String>>();
    std::thread::spawn(move || {
        if let Ok(Err(e)) = reply_rx.recv() {
            log::warn!("[audio] {reason}: restart at {position_secs:.1}s failed: {e}");
            event_sink
                .emit(
                    "audio-error",
                    serde_json::json!({
                        "kind": "playback_error",
                        "message": e,
                    }),
                )
                .ok();
        }
    });
    on_command(AudioCommand::PlayUrl {
        uri,
        start_secs: Some(position_secs),
        video_sink,
        reply: reply_tx,
    });
    // The frontend still says paused, and the rebuilt pipeline would start
    // playing without this.
    if is_paused {
        let (pause_tx, _pause_rx) = mpsc::channel();
        on_command(AudioCommand::Pause { reply: pause_tx });
    }
}

#[cfg(test)]
mod tests {
    use super::clamp_before_end;

    #[test]
    fn a_restart_position_stays_short_of_the_end() {
        let cases = [
            (12., Some(200.), 12.),
            (200., Some(200.), 199.75),
            (203., Some(200.), 199.75),
            (0.1, Some(0.2), 0.),
            (203., None, 203.),
        ];
        for (position_secs, duration_secs, expected_secs) in cases {
            assert_eq!(
                clamp_before_end(position_secs, duration_secs),
                expected_secs,
                "position {position_secs}, duration {duration_secs:?}"
            );
        }
    }
}
