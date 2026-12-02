use super::*;

const SHORT_DELAY: Duration = Duration::from_millis(10);

#[test]
fn a_lock_read_before_the_stream_ran_for_the_stale_window_is_not_trusted() {
    let start_time = Instant::now();
    let mut resync = ClockResync::default();

    assert_eq!(
        resync.update(true, false, start_time),
        ResyncStatus::Pending
    );
    let streaming_time = start_time + STALE_STATUS_WINDOW;
    assert_eq!(
        resync.update(true, true, streaming_time),
        ResyncStatus::Pending
    );
    assert_eq!(
        resync.update(
            true,
            true,
            streaming_time + STALE_STATUS_WINDOW - SHORT_DELAY
        ),
        ResyncStatus::Pending
    );
    assert_eq!(
        resync.update(true, true, streaming_time + STALE_STATUS_WINDOW),
        ResyncStatus::Locked
    );
}

#[test]
fn a_stream_restart_restarts_the_stale_window() {
    let start_time = Instant::now();
    let mut resync = ClockResync::default();

    assert_eq!(resync.update(true, true, start_time), ResyncStatus::Pending);
    let restart_time = start_time + STALE_STATUS_WINDOW - SHORT_DELAY;
    assert_eq!(
        resync.update(true, false, restart_time),
        ResyncStatus::Pending
    );
    assert_eq!(
        resync.update(true, true, restart_time),
        ResyncStatus::Pending
    );
    assert_eq!(
        resync.update(true, true, start_time + STALE_STATUS_WINDOW),
        ResyncStatus::Pending
    );
}

#[test]
fn a_wait_resumed_after_an_interruption_restarts_the_stale_window() {
    let start_time = Instant::now();
    let mut resync = ClockResync::default();

    assert_eq!(resync.update(true, true, start_time), ResyncStatus::Pending);
    resync.suspend();
    let resume_time = start_time + 2 * STALE_STATUS_WINDOW;
    assert_eq!(
        resync.update(true, true, resume_time),
        ResyncStatus::Pending
    );
    assert_eq!(
        resync.update(true, true, resume_time + STALE_STATUS_WINDOW),
        ResyncStatus::Locked
    );
}

#[test]
fn the_lock_after_a_drop_is_trusted_at_once() {
    let start_time = Instant::now();
    let mut resync = ClockResync::default();

    assert_eq!(
        resync.update(false, false, start_time),
        ResyncStatus::Pending
    );
    assert_eq!(
        resync.update(true, true, start_time + SHORT_DELAY),
        ResyncStatus::Locked
    );
}

#[test]
fn a_clock_that_never_locks_times_out() {
    let start_time = Instant::now();
    let mut resync = ClockResync::default();

    assert_eq!(
        resync.update(false, true, start_time),
        ResyncStatus::Pending
    );
    assert_eq!(
        resync.update(false, true, start_time + LOCK_TIMEOUT - SHORT_DELAY),
        ResyncStatus::Pending
    );
    assert_eq!(
        resync.update(false, true, start_time + LOCK_TIMEOUT),
        ResyncStatus::TimedOut
    );
}

#[test]
fn time_outside_the_wait_does_not_count_toward_the_timeout() {
    let start_time = Instant::now();
    let mut resync = ClockResync::default();

    assert_eq!(
        resync.update(false, true, start_time),
        ResyncStatus::Pending
    );
    resync.suspend();
    let resume_time = start_time + 2 * LOCK_TIMEOUT;
    assert_eq!(
        resync.update(false, true, resume_time),
        ResyncStatus::Pending
    );
    assert_eq!(
        resync.update(false, true, resume_time + LOCK_TIMEOUT - SHORT_DELAY),
        ResyncStatus::Pending
    );
}

#[test]
fn a_device_name_without_a_card_has_no_sync_status() {
    assert!(SyncStatusControl::open("null").is_none());
    assert!(SyncStatusControl::open("file:FILE=/dev/null,FORMAT=raw").is_none());
}
