use std::time::Duration;

use fake_tidal::Fault;
use sone_core::SoneError;
use tidal_client::tidal_api::FavoriteKind;

use super::{
    SyncScheduler, SyncTrigger, ACTIVE_INTERVAL, FIRST_RETRY_DELAY, INACTIVE_INTERVAL,
    MAX_RETRY_DELAY,
};
use crate::test_support::Fixture;
use crate::{CollectionEvent, SyncMode, SyncScope};

const DELTA_PASS: Option<(SyncMode, SyncScope)> = Some((SyncMode::Delta, SyncScope::All));

fn fail(scheduler: &mut SyncScheduler, error: SoneError) {
    scheduler.record(SyncScope::All, Err(error.into()));
}

fn assert_delay(scheduler: &SyncScheduler, expected_delay: Duration) {
    let difference = expected_delay.abs_diff(scheduler.delay());
    assert!(
        difference < Duration::from_secs(1),
        "{:?} instead of {expected_delay:?}",
        scheduler.delay()
    );
}

#[test]
fn an_active_window_syncs_more_often_than_an_inactive_one() {
    let (_requester, mut scheduler) = SyncScheduler::new();
    assert_eq!(scheduler.delay(), ACTIVE_INTERVAL);

    assert_eq!(scheduler.plan(SyncTrigger::WindowDeactivated), None);
    assert_eq!(scheduler.delay(), INACTIVE_INTERVAL);

    assert_eq!(scheduler.plan(SyncTrigger::WindowActivated), DELTA_PASS);
    assert_eq!(scheduler.delay(), ACTIVE_INTERVAL);
}

#[test]
fn a_window_activated_right_after_a_sync_does_not_sync_again() {
    let (_requester, mut scheduler) = SyncScheduler::new();
    scheduler.record(SyncScope::All, Ok(()));

    assert_eq!(scheduler.plan(SyncTrigger::WindowActivated), None);
    assert_eq!(
        scheduler.plan(SyncTrigger::Manual),
        Some((SyncMode::Full, SyncScope::All))
    );
}

#[test]
fn a_failed_sync_is_retried_with_growing_delays_until_one_succeeds() {
    let (_requester, mut scheduler) = SyncScheduler::new();
    scheduler.plan(SyncTrigger::WindowDeactivated);
    fail(&mut scheduler, SoneError::Network("offline".into()));
    assert_delay(&scheduler, FIRST_RETRY_DELAY);
    scheduler.record(SyncScope::Favorites, Ok(()));
    assert_delay(&scheduler, FIRST_RETRY_DELAY);
    for _ in 0..10 {
        fail(&mut scheduler, SoneError::Interrupted("timeout".into()));
    }
    assert_delay(&scheduler, MAX_RETRY_DELAY);

    scheduler.record(SyncScope::All, Ok(()));

    assert_delay(&scheduler, INACTIVE_INTERVAL);
}

#[test]
fn an_expired_session_is_asked_about_rarely_until_a_sync_succeeds() {
    let (_requester, mut scheduler) = SyncScheduler::new();
    fail(&mut scheduler, SoneError::NotAuthenticated);
    assert_delay(&scheduler, INACTIVE_INTERVAL);

    scheduler.record(SyncScope::Favorites, Ok(()));
    assert_delay(&scheduler, ACTIVE_INTERVAL);

    fail(&mut scheduler, SoneError::NotAuthenticated);
    fail(&mut scheduler, SoneError::Network("offline".into()));
    assert_delay(&scheduler, FIRST_RETRY_DELAY);
}

#[test]
fn edits_do_not_postpone_the_next_full_pass() {
    let (_requester, mut scheduler) = SyncScheduler::new();
    let an_hour = Duration::from_secs(3600);
    scheduler.attempted_at = tokio::time::Instant::now().checked_sub(an_hour);

    scheduler.record(SyncScope::Favorites, Ok(()));

    assert_eq!(scheduler.delay(), Duration::ZERO);
}

#[test]
fn waiting_triggers_share_one_pass() {
    let (requester, mut scheduler) = SyncScheduler::new();
    requester.request(SyncTrigger::EditSettled(SyncScope::Library));
    requester.request(SyncTrigger::WindowDeactivated);
    let plan = (SyncMode::Delta, SyncScope::Favorites);

    assert_eq!(
        scheduler.drain_triggers(plan),
        (SyncMode::Delta, SyncScope::All)
    );

    assert!(!scheduler.is_window_active);
    requester.request(SyncTrigger::EditSettled(SyncScope::Favorites));
    assert_eq!(scheduler.drain_triggers(plan), plan);
}

#[tokio::test]
async fn an_own_edit_is_reconciled_at_once() {
    let mut fixture = Fixture::start().await;
    fixture
        .server
        .fail_next("POST", "favorites/tracks", Fault::DropBeforeApply);
    fixture
        .collection
        .set_favorite(FavoriteKind::Track, "7", None, true)
        .await
        .unwrap_err();
    let collection = fixture.collection.clone();
    tokio::spawn(fixture.scheduler.run(fixture.collection));

    let wait_for_sync =
        async { while !matches!(fixture.events.recv().await, Some(CollectionEvent::Synced)) {} };
    tokio::time::timeout(Duration::from_secs(10), wait_for_sync)
        .await
        .unwrap();

    let favorite = collection
        .store()
        .find_favorite(FavoriteKind::Track, "7")
        .unwrap();
    assert_eq!(favorite, None);
}
