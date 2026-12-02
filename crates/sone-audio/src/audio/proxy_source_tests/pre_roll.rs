use std::path::Path;

use super::clock_wait::{count_written_frames, make_format, stop_writer, wait_for};
use super::*;

const FRAME_BYTES: usize = 8;
const CHUNK_FRAMES: usize = 64;
const PRE_ROLL_MILLIS: u32 = 500;
const PRE_ROLL_FRAMES: usize = 22_050;

fn make_audio_command(sample_rate: u32) -> WriterCommand {
    WriterCommand::Data(AudioChunk {
        data: vec![1; CHUNK_FRAMES * FRAME_BYTES],
        format: make_format(sample_rate),
        generation: 0,
    })
}

fn play_two_chunks_at_a_new_rate(
    output: &Path,
    pre_roll_millis: u32,
    is_video: bool,
) -> (Vec<u8>, u64) {
    let state = WriterState::default();
    state.is_video_active.store(is_video, Ordering::Release);
    state
        .pre_roll_millis
        .store(pre_roll_millis, Ordering::Relaxed);
    let (tx, handle, ..) = spawn_test_writer(
        &format!("file:FILE={},FORMAT=raw", output.display()),
        None,
        None,
        &state,
        Arc::new(RecordingSink::default()),
        CurrentCloseFlag::default(),
        TrackEndClaim::default(),
    );
    tx.send(make_audio_command(44_100)).unwrap();
    tx.send(make_audio_command(44_100)).unwrap();
    assert!(wait_for(TEST_LIMIT, || {
        count_written_frames(&state) == 2 * CHUNK_FRAMES as u64
    }));
    stop_writer(tx, handle, &state);
    (std::fs::read(output).unwrap(), count_written_frames(&state))
}

fn count_leading_silent_frames(bytes: &[u8]) -> usize {
    bytes
        .chunks(FRAME_BYTES)
        .take_while(|frame| frame.iter().all(|&byte| byte == 0))
        .count()
}

fn count_leading_audio_frames(bytes: &[u8]) -> usize {
    bytes
        .chunks(FRAME_BYTES)
        .take_while(|frame| frame.iter().all(|&byte| byte == 1))
        .count()
}

#[test]
fn a_rate_change_plays_the_pre_roll_before_the_track_without_counting_it() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("output.raw");

    let (bytes, written_frames) = play_two_chunks_at_a_new_rate(&output, PRE_ROLL_MILLIS, false);

    assert_eq!(count_leading_silent_frames(&bytes), PRE_ROLL_FRAMES);
    assert_eq!(
        count_leading_audio_frames(&bytes[PRE_ROLL_FRAMES * FRAME_BYTES..]),
        2 * CHUNK_FRAMES,
        "the track's start was cut or split by more silence"
    );
    assert_eq!(written_frames, 2 * CHUNK_FRAMES as u64);
}

#[test]
fn a_pre_roll_of_zero_adds_no_silence() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("output.raw");

    let (bytes, _) = play_two_chunks_at_a_new_rate(&output, 0, false);

    assert_eq!(count_leading_silent_frames(&bytes), 0);
    assert_eq!(count_leading_audio_frames(&bytes), 2 * CHUNK_FRAMES);
}

#[test]
fn a_video_gets_no_pre_roll() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("output.raw");

    let (bytes, _) = play_two_chunks_at_a_new_rate(&output, PRE_ROLL_MILLIS, true);

    assert_eq!(count_leading_silent_frames(&bytes), 0);
    assert_eq!(count_leading_audio_frames(&bytes), 2 * CHUNK_FRAMES);
}
