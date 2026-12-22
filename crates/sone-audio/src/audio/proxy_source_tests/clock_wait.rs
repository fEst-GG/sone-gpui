use std::sync::atomic::AtomicUsize;

use super::*;
use crate::clock_lock::{LOCK_TIMEOUT, STALE_STATUS_WINDOW};

#[derive(Clone, Default)]
struct FakeClockProbe {
    is_locked: Arc<AtomicBool>,
    read_count: Arc<AtomicUsize>,
    pause_on_first_read: Option<Arc<AtomicBool>>,
}

impl ClockLockProbe for FakeClockProbe {
    fn is_locked(&self) -> bool {
        let read_count = self.read_count.fetch_add(1, Ordering::AcqRel);
        if let Some(paused) = self
            .pause_on_first_read
            .as_ref()
            .filter(|_| read_count == 0)
        {
            paused.store(true, Ordering::Release);
        }
        self.is_locked.load(Ordering::Acquire)
    }
}

impl FakeClockProbe {
    fn wait_for_reads(&self) -> bool {
        let read_count = self.read_count.load(Ordering::Acquire);
        wait_for(TEST_LIMIT, || {
            self.read_count.load(Ordering::Acquire) > read_count + 2
        })
    }
}

fn spawn_gated_writer(probe: Option<&FakeClockProbe>, state: &WriterState) -> AlsaWriterParts {
    spawn_test_writer(
        "null",
        None,
        probe.map(|probe| Box::new(probe.clone()) as Box<dyn ClockLockProbe>),
        state,
        Arc::new(RecordingSink::default()),
        CurrentCloseFlag::default(),
        TrackEndClaim::default(),
    )
}

pub(super) fn make_format(sample_rate: u32) -> PcmFormat {
    PcmFormat {
        sample_rate,
        channels: 2,
        gst_format: "S32LE".into(),
        bytes_per_sample: 4,
    }
}

fn make_data_command(sample_rate: u32) -> WriterCommand {
    WriterCommand::Data(AudioChunk {
        data: vec![0; 8],
        format: make_format(sample_rate),
        generation: 0,
    })
}

pub(super) fn wait_for(limit: std::time::Duration, is_done: impl Fn() -> bool) -> bool {
    let deadline = std::time::Instant::now() + limit;
    while !is_done() {
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::yield_now();
    }
    true
}

pub(super) fn count_written_frames(state: &WriterState) -> u64 {
    state.frames_written.load(Ordering::Relaxed)
}

pub(super) fn stop_writer(
    tx: crossbeam_channel::Sender<WriterCommand>,
    handle: JoinHandle<()>,
    state: &WriterState,
) {
    let lingering_writer = shutdown_writer(
        Some(tx),
        Some(handle),
        Some(Arc::clone(&state.stop)),
        &state.paused,
        TEST_SHUTDOWN,
    );
    assert!(
        lingering_writer.is_none(),
        "the writer did not stop in time"
    );
}

#[test]
fn a_rate_change_holds_the_audio_until_the_clock_locks() {
    let probe = FakeClockProbe::default();
    probe.is_locked.store(true, Ordering::Release);
    let state = WriterState::default();
    let (tx, handle, ..) = spawn_gated_writer(Some(&probe), &state);
    tx.send(make_data_command(48_000)).unwrap();
    assert!(wait_for(TEST_LIMIT, || count_written_frames(&state) == 1));

    probe.is_locked.store(false, Ordering::Release);
    tx.send(WriterCommand::FormatHint(make_format(44_100)))
        .unwrap();
    tx.send(make_data_command(44_100)).unwrap();

    assert!(
        probe.wait_for_reads(),
        "the writer never waited on the clock"
    );
    assert_eq!(
        count_written_frames(&state),
        1,
        "audio was written before the clock locked"
    );
    probe.is_locked.store(true, Ordering::Release);
    assert!(
        wait_for(TEST_LIMIT, || count_written_frames(&state) == 2),
        "the held audio was not written once the clock locked"
    );
    stop_writer(tx, handle, &state);
}

#[test]
fn a_lock_read_right_after_a_rate_change_is_not_trusted() {
    let probe = FakeClockProbe::default();
    probe.is_locked.store(true, Ordering::Release);
    let state = WriterState::default();
    let (tx, handle, ..) = spawn_gated_writer(Some(&probe), &state);
    tx.send(make_data_command(48_000)).unwrap();
    assert!(wait_for(TEST_LIMIT, || count_written_frames(&state) == 1));

    let reopen_time = std::time::Instant::now();
    tx.send(WriterCommand::FormatHint(make_format(44_100)))
        .unwrap();
    tx.send(make_data_command(44_100)).unwrap();

    assert!(wait_for(TEST_LIMIT, || count_written_frames(&state) == 2));
    assert!(
        reopen_time.elapsed() >= STALE_STATUS_WINDOW,
        "audio was written on the lock read before the clock could drop"
    );
    stop_writer(tx, handle, &state);
}

#[test]
fn a_clock_that_never_locks_holds_the_audio_only_until_the_timeout() {
    let probe = FakeClockProbe::default();
    let state = WriterState::default();
    let start_time = std::time::Instant::now();
    let (tx, handle, ..) = spawn_gated_writer(Some(&probe), &state);

    tx.send(make_data_command(48_000)).unwrap();

    assert!(
        wait_for(LOCK_TIMEOUT + TEST_LIMIT, || count_written_frames(&state)
            == 1),
        "the audio was held past the timeout"
    );
    assert!(start_time.elapsed() >= LOCK_TIMEOUT);
    stop_writer(tx, handle, &state);
}

#[test]
fn a_stop_during_the_clock_wait_ends_the_writer_at_once() {
    let probe = FakeClockProbe::default();
    let state = WriterState::default();
    let (tx, handle, ..) = spawn_gated_writer(Some(&probe), &state);
    tx.send(make_data_command(48_000)).unwrap();
    assert!(
        probe.wait_for_reads(),
        "the writer never waited on the clock"
    );

    stop_writer(tx, handle, &state);

    assert_eq!(count_written_frames(&state), 0);
}

#[test]
fn a_seek_during_the_clock_wait_is_taken_at_once_and_the_wait_goes_on() {
    let probe = FakeClockProbe::default();
    let state = WriterState::default();
    let (tx, handle, ..) = spawn_gated_writer(Some(&probe), &state);
    tx.send(make_data_command(48_000)).unwrap();
    assert!(
        probe.wait_for_reads(),
        "the writer never waited on the clock"
    );

    state.is_seek_pending.store(true, Ordering::Release);
    tx.send(WriterCommand::Flush).unwrap();

    assert!(
        wait_for(TEST_LIMIT, || !state
            .is_seek_pending
            .load(Ordering::Acquire)),
        "the seek waited for the clock"
    );
    tx.send(make_data_command(48_000)).unwrap();
    assert!(
        probe.wait_for_reads(),
        "the audio after the seek did not wait on the clock"
    );
    assert_eq!(
        count_written_frames(&state),
        0,
        "audio was written before the clock locked"
    );
    probe.is_locked.store(true, Ordering::Release);
    assert!(
        wait_for(TEST_LIMIT, || count_written_frames(&state) == 1),
        "the audio after the seek was not written once the clock locked"
    );
    stop_writer(tx, handle, &state);
}

#[test]
fn a_card_without_the_sync_status_writes_at_once() {
    let state = WriterState::default();
    let (tx, handle, ..) = spawn_gated_writer(None, &state);

    tx.send(WriterCommand::FormatHint(make_format(44_100)))
        .unwrap();
    tx.send(make_data_command(44_100)).unwrap();

    assert!(
        wait_for(TEST_LIMIT, || count_written_frames(&state) == 1),
        "a card without a lock status held the audio back"
    );
    stop_writer(tx, handle, &state);
}

#[test]
fn a_rate_change_after_a_track_end_holds_the_audio_until_the_clock_locks() {
    let probe = FakeClockProbe::default();
    probe.is_locked.store(true, Ordering::Release);
    let state = WriterState::default();
    let sink = Arc::new(RecordingSink::default());
    let (tx, handle, ..) = spawn_test_writer(
        "null",
        None,
        Some(Box::new(probe.clone())),
        &state,
        sink.clone(),
        CurrentCloseFlag::default(),
        TrackEndClaim::default(),
    );
    tx.send(make_data_command(48_000)).unwrap();
    tx.send(WriterCommand::EndOfTrack {
        ending: TrackEnding::Finished,
        generation: 0,
        close_flag: PipelineCloseFlag::default(),
    })
    .unwrap();
    assert!(
        wait_for(TEST_LIMIT, || sink
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|name| name == "track-finished")),
        "the first track never finished"
    );

    probe.is_locked.store(false, Ordering::Release);
    tx.send(make_data_command(44_100)).unwrap();

    assert!(
        probe.wait_for_reads(),
        "the idle writer never waited on the clock"
    );
    assert_eq!(
        count_written_frames(&state),
        1,
        "audio was written before the clock locked"
    );
    probe.is_locked.store(true, Ordering::Release);
    assert!(
        wait_for(TEST_LIMIT, || count_written_frames(&state) == 2),
        "the held audio was not written once the clock locked"
    );
    stop_writer(tx, handle, &state);
}

#[test]
fn a_pause_during_the_clock_wait_keeps_the_held_audio() {
    let state = WriterState::default();
    let probe = FakeClockProbe {
        pause_on_first_read: Some(Arc::clone(&state.paused)),
        ..FakeClockProbe::default()
    };
    let (tx, handle, ..) = spawn_gated_writer(Some(&probe), &state);
    tx.send(make_data_command(48_000)).unwrap();
    assert!(wait_for(TEST_LIMIT, || probe
        .read_count
        .load(Ordering::Acquire)
        > 0));

    probe.is_locked.store(true, Ordering::Release);
    state.paused.store(false, Ordering::Release);

    assert!(
        wait_for(TEST_LIMIT, || count_written_frames(&state) == 1),
        "the audio held across the pause was lost"
    );
    stop_writer(tx, handle, &state);
    assert_eq!(
        count_written_frames(&state),
        1,
        "the held audio was written twice"
    );
}

#[test]
fn a_video_is_written_without_waiting_on_the_clock() {
    let probe = FakeClockProbe::default();
    let state = WriterState::default();
    state.is_video_active.store(true, Ordering::Release);
    let (tx, handle, ..) = spawn_gated_writer(Some(&probe), &state);

    tx.send(make_data_command(48_000)).unwrap();

    assert!(
        wait_for(TEST_LIMIT, || count_written_frames(&state) == 1),
        "a video's sound waited on the clock"
    );
    assert_eq!(probe.read_count.load(Ordering::Acquire), 0);
    stop_writer(tx, handle, &state);
}
