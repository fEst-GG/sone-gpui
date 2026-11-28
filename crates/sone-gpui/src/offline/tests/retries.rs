use std::time::Duration;

use fake_tidal::FakeTidal;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use tokio::sync::mpsc::UnboundedSender;

use super::failures::{
    confirm_start, disable_gapless, open_streaming_player, play, playback_requests, rate_limit,
    release_cooldown, toasts,
};
use super::gapless::{calls, current_id, make_tracks};
use crate::collection::test_support::{connect_library, wait_until};
use crate::playback::{AudioCall, AudioEvent, Player};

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
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();

    assert_eq!(playback_requests(&server), 1);
}

#[gpui_kit::test]
fn playing_during_the_rate_limit_wait_keeps_the_retry(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
    rate_limit(&server, 2);
    player.update(cx, |player, cx| player.play_next(cx));
    wait_for_rate_limit_toast(cx);

    player.update(cx, |player, cx| player.toggle_play(cx));
    cx.run_until_parked();
    assert_eq!(playback_requests(&server), 2);
    release_cooldown(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    wait_until(cx, |_| playback_requests(&server) == 3);

    assert_eq!(current_id(&player, cx), Some(2));
}

#[gpui_kit::test]
fn a_rate_limited_repeat_one_replay_retries_the_same_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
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
    cx.executor().advance_clock(Duration::from_secs(10));
    wait_until(cx, |_| playback_requests(&server) == 3);
    assert_eq!(current_id(&player, cx), Some(1));
}

#[gpui_kit::test]
fn a_rate_limited_repeat_all_restart_is_requeued_and_replayed(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
    player.update(cx, |player, cx| player.cycle_repeat(cx));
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
    cx.executor().advance_clock(Duration::from_secs(10));
    wait_until(cx, |_| playback_requests(&server) == 4);
    assert_eq!(current_id(&player, cx), Some(1));
}

#[gpui_kit::test]
fn a_rate_limited_previous_is_not_retried_and_keeps_the_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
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
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();

    assert_eq!(current_id(&player, cx), Some(2));
    assert_eq!(playback_requests(&server), 3);
}

#[gpui_kit::test]
fn stopping_drops_a_pending_busy_device_retry(cx: &mut TestAppContext) {
    let _server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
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

fn step_to_next(
    player: &Entity<Player>,
    events: &UnboundedSender<AudioEvent>,
    cx: &mut VisualTestContext,
) -> Option<u64> {
    player.update(cx, |player, cx| player.play_next(cx));
    confirm_start(player, events, cx);
    current_id(player, cx)
}

fn resume_after_wait(server: &FakeTidal, requests: usize, cx: &mut VisualTestContext) {
    release_cooldown(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    wait_until(cx, |_| playback_requests(server) == requests);
}

#[gpui_kit::test]
fn a_track_added_during_the_rate_limit_wait_plays_after_the_waiting_context_track(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    play(&player, &[1, 2, 3], cx);
    confirm_start(&player, &events, cx);
    rate_limit(&server, 2);
    player.update(cx, |player, cx| player.play_next(cx));
    wait_for_rate_limit_toast(cx);

    player.update(cx, |player, cx| player.insert_next(make_tracks(&[9]), cx));
    resume_after_wait(&server, 3, cx);
    confirm_start(&player, &events, cx);

    assert_eq!(current_id(&player, cx), Some(2));
    assert_eq!(step_to_next(&player, &events, cx), Some(9));
    assert_eq!(step_to_next(&player, &events, cx), Some(3));
}

#[gpui_kit::test]
fn a_track_added_during_the_rate_limit_wait_plays_after_the_waiting_queued_track(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
    player.update(cx, |player, cx| {
        player.add_to_queue(make_tracks(&[7, 8]), cx)
    });
    rate_limit(&server, 2);
    player.update(cx, |player, cx| player.play_next(cx));
    wait_for_rate_limit_toast(cx);

    player.update(cx, |player, cx| player.insert_next(make_tracks(&[9]), cx));
    resume_after_wait(&server, 3, cx);
    confirm_start(&player, &events, cx);

    assert_eq!(current_id(&player, cx), Some(7));
    assert_eq!(step_to_next(&player, &events, cx), Some(9));
    assert_eq!(step_to_next(&player, &events, cx), Some(8));
}
