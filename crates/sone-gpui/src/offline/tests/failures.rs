use std::time::Duration;

use fake_tidal::{FakeTidal, Fault};
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use super::gapless::{calls, current_id, make_tracks};
use super::{make_player, open_favorites};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, serve_next_stream, wait_until};
use crate::playback::{AudioCall, AudioEvent, GaplessSettings, PlaybackSource, Player};
use crate::toast::Toaster;

pub(super) fn open_streaming_player(
    cx: &mut TestAppContext,
) -> (
    Entity<Player>,
    UnboundedSender<AudioEvent>,
    &mut VisualTestContext,
) {
    let (sender, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    (player, sender, cx)
}

pub(super) fn play(player: &Entity<Player>, ids: &[u64], cx: &mut VisualTestContext) {
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "P".into(),
    };
    player.update(cx, |player, cx| {
        player.play_queue(make_tracks(ids), 0, source, cx)
    });
}

pub(super) fn disable_gapless(
    player: &gpui_kit::Entity<crate::playback::Player>,
    cx: &mut VisualTestContext,
) {
    let settings = GaplessSettings {
        is_gapless: false,
        is_exclusive: false,
        is_bit_perfect: false,
    };
    player.update(cx, |player, cx| player.apply_gapless_settings(settings, cx));
}

pub(super) fn toasts(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| {
        let messages = Toaster::global(cx).read(cx).messages();
        messages.into_iter().map(|(_, message)| message).collect()
    })
}

pub(super) fn release_cooldown(cx: &mut VisualTestContext) {
    cx.update(|_, cx| AppState::global(cx).tidal_client.gate().release());
}

pub(super) fn playback_requests(server: &FakeTidal) -> usize {
    server.requests_to("GET", "playbackinfo").len()
}

pub(super) fn rate_limit(server: &FakeTidal, retry_after_secs: u64) {
    let body = format!(r#"{{"retryAfterSecs":{retry_after_secs}}}"#);
    server.fail_next("GET", "playbackinfo", Fault::Status(429, body));
}

pub(super) fn confirm_start(
    player: &Entity<Player>,
    events: &UnboundedSender<AudioEvent>,
    cx: &mut VisualTestContext,
) {
    wait_until(cx, |cx| {
        player.read_with(cx, |player, _| player.is_stream_resolved())
    });
    let generation = player.read_with(cx, |player, _| player.play_generation());
    let result = Ok(());
    let event = AudioEvent::PlayStarted { generation, result };
    events.send(event).unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_rate_limited_track_is_retried_once_the_cooldown_lapses(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, _events, cx) = open_streaming_player(cx);
    rate_limit(&server, 2);

    play(&player, &[1], cx);
    wait_until(cx, |cx| {
        toasts(cx).iter().any(|m| m.starts_with("Too many"))
    });

    assert_eq!(current_id(&player, cx), None);
    release_cooldown(cx);
    serve_next_stream(&server);
    cx.executor().advance_clock(Duration::from_secs(10));
    wait_until(cx, |_| playback_requests(&server) == 2);
    assert_eq!(current_id(&player, cx), Some(1));
}

#[gpui_kit::test]
fn playing_something_else_cancels_the_rate_limit_retry(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, _events, cx) = open_streaming_player(cx);
    rate_limit(&server, 2);
    play(&player, &[1], cx);
    wait_until(cx, |cx| {
        toasts(cx).iter().any(|m| m.starts_with("Too many"))
    });

    release_cooldown(cx);
    serve_next_stream(&server);
    play(&player, &[2], cx);
    wait_until(cx, |_| playback_requests(&server) == 2);
    cx.executor().advance_clock(Duration::from_secs(30));
    cx.run_until_parked();

    assert_eq!(playback_requests(&server), 2);
    assert_eq!(current_id(&player, cx), Some(2));
}

#[gpui_kit::test]
fn a_busy_device_is_retried_and_finally_reported(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    serve_next_stream(&server);
    play(&player, &[1], cx);
    wait_until(cx, |cx| {
        player.read_with(cx, |player, _| player.is_stream_resolved())
    });
    let generation = player.read_with(cx, |player, _| player.play_generation());
    let busy = || AudioEvent::PlayStarted {
        generation,
        result: Err("device_busy".into()),
    };
    let plays = |cx: &mut VisualTestContext| {
        calls(cx)
            .iter()
            .filter(|call| matches!(call, AudioCall::Play { .. }))
            .count()
    };

    events.send(busy()).unwrap();
    cx.run_until_parked();
    assert!(toasts(cx).contains(&"Preparing exclusive audio…".to_string()));
    for attempt in 1..=10 {
        cx.executor().advance_clock(Duration::from_millis(500));
        wait_until(cx, |cx| plays(cx) == attempt + 1);
        events.send(busy()).unwrap();
        cx.run_until_parked();
    }

    let message = "Audio device is busy — close other apps using it";
    assert!(toasts(cx).contains(&message.to_string()));
    assert!(player.read_with(cx, |player, _| !player.is_playing()));
}

#[gpui_kit::test]
fn a_failed_start_returns_to_the_previous_track_and_keeps_the_next_queued(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    serve_next_stream(&server);
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
    for _ in 0..4 {
        server.fail_next("GET", "playbackinfo", Fault::Status(500, "{}".into()));
    }

    player.update(cx, |player, cx| player.play_next(cx));
    wait_until(cx, |cx| toasts(cx).contains(&"Playback failed".to_string()));

    assert_eq!(current_id(&player, cx), Some(1));
    assert!(player.read_with(cx, |player, _| !player.is_playing()));
    let queued = player.read_with(cx, |player, _| player.queue_len());
    assert_eq!(queued, 2);
}

#[gpui_kit::test]
fn a_resampling_notice_and_a_device_error_are_shown(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    serve_next_stream(&server);
    play(&player, &[1], cx);
    confirm_start(&player, &events, cx);

    let notice = |name: &str, payload: &str| AudioEvent::Pipeline {
        name: name.into(),
        payload: payload.into(),
    };
    events
        .send(notice("audio-resampled", r#"{"from":44100,"to":48000}"#))
        .unwrap();
    events
        .send(notice("audio-error", r#"{"kind":"device_busy"}"#))
        .unwrap();
    cx.run_until_parked();

    let shown = toasts(cx);
    assert!(shown.contains(&"DAC doesn't support 44.1kHz — resampling to 48kHz".to_string()));
    assert!(shown.contains(&"Audio device is busy — close other apps using it".to_string()));
}
