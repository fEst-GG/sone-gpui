use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use fake_tidal::FakeTidal;
use gpui_kit::{Context, Entity, TestAppContext, VisualTestContext};
use tokio::sync::mpsc::UnboundedSender;

use super::failures::{confirm_start, open_streaming_player, play, playback_requests};
use super::gapless::calls;
use super::playback::fail_playback;
use crate::collection::test_support::{connect_library, wait_until};
use crate::playback::{AudioCall, AudioEvent, Player, Seeked};

const IDLE_TIME: Duration = Duration::from_secs(600);
const PAUSE_POSITION_SECS: f32 = 30.;

#[gpui_kit::test]
fn seeking_a_started_track_announces_the_position(cx: &mut TestAppContext) {
    let _server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    play(&player, &[1], cx);
    confirm_start(&player, &events, cx);
    let positions = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&positions);
    let subscription = cx.update(|_, cx| {
        cx.subscribe(&player, move |_, event: &Seeked, _| {
            recorded.borrow_mut().push(event.position_secs)
        })
    });

    player.update(cx, |player, cx| player.seek(42., cx));

    assert_eq!(*positions.borrow(), [42.]);
    drop(subscription);
}

struct StreamFixture<'a> {
    server: FakeTidal,
    player: Entity<Player>,
    events: UnboundedSender<AudioEvent>,
    cx: &'a mut VisualTestContext,
}

fn start_paused_stream(cx: &mut TestAppContext) -> StreamFixture<'_> {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    play(&player, &[1], cx);
    confirm_start(&player, &events, cx);
    player.update(cx, |player, cx| {
        player.force_position(PAUSE_POSITION_SECS, true, cx);
        player.pause(cx);
    });
    StreamFixture {
        server,
        player,
        events,
        cx,
    }
}

fn fail_and_wait_for_renewal(fixture: &mut StreamFixture) -> (Option<f32>, bool) {
    let request_count = playback_requests(&fixture.server);
    let play_count = list_plays(fixture.cx).len();
    fail_playback("playback_error", &fixture.events, fixture.cx);
    wait_until(fixture.cx, |cx| list_plays(cx).len() > play_count);
    assert_eq!(playback_requests(&fixture.server), request_count + 1);
    let Some(AudioCall::Play { start_secs, .. }) = list_plays(fixture.cx).pop() else {
        unreachable!();
    };
    let is_playing = fixture
        .player
        .read_with(fixture.cx, |player, _| player.is_playing());
    (start_secs, is_playing)
}

fn list_plays(cx: &mut VisualTestContext) -> Vec<AudioCall> {
    calls(cx)
        .into_iter()
        .filter(|call| matches!(call, AudioCall::Play { .. }))
        .collect()
}

fn update_player(
    fixture: &mut StreamFixture,
    change: impl FnOnce(&mut Player, &mut Context<Player>),
) {
    fixture.player.update(fixture.cx, change);
}

#[gpui_kit::test]
fn a_long_paused_stream_that_fails_on_a_seek_is_renewed_there_and_stays_paused(
    cx: &mut TestAppContext,
) {
    let mut fixture = start_paused_stream(cx);
    fixture.cx.executor().advance_clock(IDLE_TIME);
    update_player(&mut fixture, |player, cx| player.seek(42., cx));

    let renewal = fail_and_wait_for_renewal(&mut fixture);

    assert_eq!(renewal, (Some(42.), false));
}

#[gpui_kit::test]
fn a_long_paused_stream_that_fails_on_resume_is_renewed_where_it_paused(cx: &mut TestAppContext) {
    let mut fixture = start_paused_stream(cx);
    fixture.cx.executor().advance_clock(IDLE_TIME);
    update_player(&mut fixture, |player, cx| player.resume(cx));

    let renewal = fail_and_wait_for_renewal(&mut fixture);

    assert_eq!(renewal, (Some(PAUSE_POSITION_SECS), true));
}

#[gpui_kit::test]
fn a_fresh_stream_that_fails_stops(cx: &mut TestAppContext) {
    let fixture = start_paused_stream(cx);
    let request_count = playback_requests(&fixture.server);

    fail_playback("playback_error", &fixture.events, fixture.cx);

    assert!(fixture
        .player
        .read_with(fixture.cx, |player, _| player.is_stopped()));
    assert_eq!(playback_requests(&fixture.server), request_count);
}
