use std::time::Duration;

use gpui_kit::{TestAppContext, VisualTestContext};

use super::failures::{
    confirm_start, open_streaming_player, play, playback_requests, rate_limit, release_cooldown,
    toasts,
};
use super::gapless::{calls, current_id};
use crate::collection::test_support::{connect_library, serve_next_stream, wait_until};
use crate::playback::{AudioCall, AudioEvent, GaplessSettings};

fn disable_gapless(player: &gpui_kit::Entity<crate::playback::Player>, cx: &mut VisualTestContext) {
    let settings = GaplessSettings {
        is_gapless: false,
        is_exclusive: false,
        is_bit_perfect: false,
    };
    player.update(cx, |player, cx| player.apply_gapless_settings(settings, cx));
}

fn wait_for_rate_limit_toast(cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        toasts(cx).iter().any(|m| m.starts_with("Too many"))
    });
}

#[gpui_kit::test]
fn pausing_during_the_rate_limit_wait_cancels_the_retry(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, _events, cx) = open_streaming_player(cx);
    rate_limit(&server, 2);
    play(&player, &[1], cx);
    wait_for_rate_limit_toast(cx);

    player.update(cx, |player, cx| player.pause(cx));
    release_cooldown(cx);
    serve_next_stream(&server);
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();

    assert_eq!(playback_requests(&server), 1);
}

#[gpui_kit::test]
fn playing_during_the_rate_limit_wait_keeps_the_retry(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    serve_next_stream(&server);
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
    rate_limit(&server, 2);
    player.update(cx, |player, cx| player.play_next(cx));
    wait_for_rate_limit_toast(cx);

    player.update(cx, |player, cx| player.toggle_play(cx));
    cx.run_until_parked();
    assert_eq!(playback_requests(&server), 2);
    release_cooldown(cx);
    serve_next_stream(&server);
    cx.executor().advance_clock(Duration::from_secs(10));
    wait_until(cx, |_| playback_requests(&server) == 3);

    assert_eq!(current_id(&player, cx), Some(2));
}

#[gpui_kit::test]
fn a_rate_limited_repeat_one_replay_retries_the_same_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    serve_next_stream(&server);
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
    player.update(cx, |player, cx| player.cycle_repeat(cx));
    player.update(cx, |player, cx| player.cycle_repeat(cx));
    rate_limit(&server, 2);

    events
        .send(AudioEvent::Pipeline {
            name: "track-finished".into(),
            payload: "{}".into(),
        })
        .unwrap();
    wait_for_rate_limit_toast(cx);

    assert_eq!(current_id(&player, cx), Some(1));
    release_cooldown(cx);
    serve_next_stream(&server);
    cx.executor().advance_clock(Duration::from_secs(10));
    wait_until(cx, |_| playback_requests(&server) == 3);
    assert_eq!(current_id(&player, cx), Some(1));
}

#[gpui_kit::test]
fn a_rate_limited_repeat_all_restart_is_requeued_and_replayed(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    serve_next_stream(&server);
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
    player.update(cx, |player, cx| player.cycle_repeat(cx));
    serve_next_stream(&server);
    player.update(cx, |player, cx| player.play_next(cx));
    confirm_start(&player, &events, cx);
    rate_limit(&server, 2);

    events
        .send(AudioEvent::Pipeline {
            name: "track-finished".into(),
            payload: "{}".into(),
        })
        .unwrap();
    wait_for_rate_limit_toast(cx);

    assert_eq!(current_id(&player, cx), Some(2));
    assert_eq!(player.read_with(cx, |player, _| player.queue_len()), 3);
    release_cooldown(cx);
    serve_next_stream(&server);
    cx.executor().advance_clock(Duration::from_secs(10));
    wait_until(cx, |_| playback_requests(&server) == 4);
    assert_eq!(current_id(&player, cx), Some(1));
}

#[gpui_kit::test]
fn a_rate_limited_previous_is_not_retried_and_keeps_the_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    serve_next_stream(&server);
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
    serve_next_stream(&server);
    player.update(cx, |player, cx| player.play_next(cx));
    confirm_start(&player, &events, cx);
    rate_limit(&server, 2);

    player.update(cx, |player, cx| player.play_previous(cx));
    wait_until(cx, |cx| {
        toasts(cx)
            .iter()
            .any(|m| m.starts_with("Too many requests — try again"))
    });
    release_cooldown(cx);
    serve_next_stream(&server);
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();

    assert_eq!(current_id(&player, cx), Some(2));
    assert_eq!(playback_requests(&server), 3);
}

#[gpui_kit::test]
fn stopping_drops_a_pending_busy_device_retry(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    serve_next_stream(&server);
    play(&player, &[1], cx);
    wait_until(cx, |cx| {
        player.read_with(cx, |player, _| player.is_stream_resolved())
    });
    let generation = player.read_with(cx, |player, _| player.play_generation());
    let result = Err("device_busy".into());
    events
        .send(AudioEvent::PlayStarted { generation, result })
        .unwrap();
    cx.run_until_parked();
    assert!(player.read_with(cx, |player, _| player.has_pending_retry()));

    player.update(cx, |player, cx| player.stop(cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    assert!(player.read_with(cx, |player, _| !player.has_pending_retry()));
    let plays = calls(cx)
        .iter()
        .filter(|call| matches!(call, AudioCall::Play { .. }))
        .count();
    assert_eq!(plays, 1);
}
