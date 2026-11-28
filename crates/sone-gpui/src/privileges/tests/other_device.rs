use super::*;
use sone_services::streaming_privileges::TakeoverNotice;

use crate::privileges::{ActivePrivileges, OtherDevice, OtherSession};

fn read_other(cx: &mut VisualTestContext) -> Option<OtherSession> {
    cx.update(|_, cx| OtherDevice::global(cx).read(cx).session().cloned())
}

fn make_timed_notification(session_id: &str, name: &str, started_at: u64) -> String {
    json!({
        "type": "PRIVILEGED_SESSION_NOTIFICATION",
        "payload": { "sessionId": session_id, "clientDisplayName": name, "startedAt": started_at },
    })
    .to_string()
}

fn take_over(fixture: &Fixture, cx: &mut VisualTestContext) {
    let message = make_timed_notification("other-session", "Kitchen speaker", 1_700_000_000_123);
    fixture.server.socket().send(&message);
    wait_until(cx, |cx| read_other(cx).is_some());
}

fn expected_session() -> OtherSession {
    OtherSession {
        device: Some("Kitchen speaker".into()),
        started_at_ms: Some(1_700_000_000_123),
    }
}

#[gpui_kit::test]
fn a_takeover_while_idle_records_the_device_and_start_time_without_a_toast(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);

    take_over(&fixture, cx);

    assert_eq!(read_other(cx), Some(expected_session()));
    assert!(read_toasts(cx).is_empty());
}

#[gpui_kit::test]
fn a_takeover_while_playing_pauses_toasts_and_records_the_device(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    play(&fixture, &[1], cx);

    take_over(&fixture, cx);

    assert!(!fixture
        .player
        .read_with(cx, |player, _| player.is_playing()));
    assert_eq!(read_toasts(cx).len(), 1);
    assert_eq!(read_other(cx), Some(expected_session()));
}

#[gpui_kit::test]
fn our_own_session_records_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);

    fixture
        .server
        .socket()
        .send(&make_timed_notification("own-session", "This very app", 5));
    fixture.server.socket().send(r#"{"type":"RECONNECT"}"#);
    wait_until(cx, |_| fixture.server.socket().connection_count() == 2);

    assert_eq!(read_other(cx), None);
}

#[gpui_kit::test]
fn resuming_playback_clears_the_record(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    play(&fixture, &[1], cx);
    take_over(&fixture, cx);

    fixture.player.update(cx, |player, cx| player.resume(cx));

    assert_eq!(read_other(cx), None);
}

#[gpui_kit::test]
fn a_play_chosen_by_the_user_clears_the_record(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    take_over(&fixture, cx);

    play(&fixture, &[1], cx);

    assert_eq!(read_other(cx), None);
}

#[gpui_kit::test]
fn signing_out_clears_the_record(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    take_over(&fixture, cx);

    fixture
        .player
        .update(cx, |_, cx| cx.emit(PlayEvent::SignedOut));

    assert_eq!(read_other(cx), None);
}

#[gpui_kit::test]
fn a_takeover_while_a_chosen_track_loads_keeps_the_bar_and_the_privileges(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    serve_next_stream(&fixture.server);
    fixture.player.update(cx, |player, cx| {
        let source = PlaybackSource {
            kind: "album".into(),
            id: "9".into(),
            name: "Album".into(),
        };
        player.play_queue(make_tracks(&[1]), 0, source, cx)
    });
    take_over(&fixture, cx);

    confirm_start(&fixture, cx);

    assert_eq!(read_other(cx), Some(expected_session()));
    assert!(read_sent_types(&fixture).is_empty());
}

#[gpui_kit::test]
fn a_takeover_from_before_a_disconnect_is_ignored(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    let stale_epoch = cx.update(|_, cx| AppState::global(cx).privileges.epoch());
    cx.update(|_, cx| AppState::global(cx).privileges.disconnect());
    let notice = TakeoverNotice {
        device: Some("Kitchen speaker".into()),
        started_at_ms: Some(1),
        epoch: stale_epoch,
    };
    let privileges = cx.update(|_, cx| cx.global::<ActivePrivileges>().0.clone());

    privileges.update(cx, |privileges, cx| privileges.handle_takeover(notice, cx));

    assert_eq!(read_other(cx), None);
}
