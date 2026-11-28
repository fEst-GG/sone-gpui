use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use sone_store::OfflineCollection;
use tokio::sync::mpsc::unbounded_channel;

use super::failures::{confirm_start, open_streaming_player, play};
use super::gapless::calls;
use super::playback::{fail_playback, finish_start, make_connected_player, start_with_file};
use super::{enable, love, wait_until_ready};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, serve_next_legacy_stream, wait_until};
use crate::playback::{AudioCall, AudioEvent, Player, Seeked};

const SAVED_SECS: f32 = 13.;

fn read_saved_position(cx: &mut VisualTestContext) -> Option<f64> {
    let store = cx.update(|_, cx| AppState::global(cx).collection.store().clone());
    let position = store.preference("playback_position").ok().flatten()?;
    position["position_secs"].as_f64()
}

fn quit_at_saved_position(player: &Entity<Player>, cx: &mut VisualTestContext) {
    player.update(cx, |player, cx| {
        player.force_position(SAVED_SECS, true, cx);
        player.stop(cx);
    });
    cx.executor().advance_clock(Duration::from_secs(2));
    wait_until(cx, |cx| {
        read_saved_position(cx) == Some(f64::from(SAVED_SECS))
    });
}

fn list_plays(cx: &mut VisualTestContext) -> Vec<AudioCall> {
    calls(cx)
        .into_iter()
        .filter(|call| matches!(call, AudioCall::Play { .. }))
        .collect()
}

struct RestoredStart {
    plays: Vec<AudioCall>,
    positions: Vec<f32>,
    seeks: Vec<f32>,
}

fn restore_and_play(
    configure: impl FnOnce(&mut Player),
    result: Result<(), String>,
    cx: &mut VisualTestContext,
) -> RestoredStart {
    let (events, receiver) = unbounded_channel();
    let player = cx.new(|cx| Player::new(receiver, 1., "LOSSLESS".into(), false, cx));
    player.update(cx, |player, cx| {
        configure(player);
        player.restore(cx);
    });
    let seeks = Rc::new(RefCell::new(Vec::new()));
    let seek_log = Rc::clone(&seeks);
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&player, move |_, event: &Seeked, _| {
            seek_log.borrow_mut().push(event.position_secs)
        })
    });
    let read_position =
        |cx: &mut VisualTestContext| player.read_with(cx, |player, _| player.position_secs());
    let play_count = list_plays(cx).len();
    let mut positions = vec![read_position(cx)];

    player.update(cx, |player, cx| player.toggle_play(cx));
    positions.push(read_position(cx));
    wait_until(cx, |cx| list_plays(cx).len() > play_count);
    positions.push(read_position(cx));
    let generation = player.read_with(cx, |player, _| player.play_generation());
    let is_failed = result.is_err();
    events
        .send(AudioEvent::PlayStarted { generation, result })
        .unwrap();
    cx.run_until_parked();
    if is_failed {
        wait_until(cx, |cx| list_plays(cx).len() > play_count + 1);
    }
    positions.push(read_position(cx));

    let seeks = seeks.borrow().clone();
    RestoredStart {
        plays: list_plays(cx).split_off(play_count),
        positions,
        seeks,
    }
}

fn assert_played_from_saved_position(play: &AudioCall, uri_prefix: &str) {
    let AudioCall::Play { uri, start_secs } = play else {
        unreachable!();
    };
    assert!(uri.starts_with(uri_prefix), "played {uri}");
    assert_eq!(*start_secs, Some(SAVED_SECS));
}

fn assert_resumed(uri_prefix: &str, start: RestoredStart) {
    let [play] = start.plays.as_slice() else {
        panic!("expected one play, got {:?}", start.plays);
    };
    assert_played_from_saved_position(play, uri_prefix);
    assert_eq!(start.positions, [SAVED_SECS; 4]);
    assert_eq!(start.seeks, [SAVED_SECS]);
}

#[gpui_kit::test]
fn a_restored_dash_track_starts_at_its_saved_position(cx: &mut TestAppContext) {
    let _server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    play(&player, &[1], cx);
    confirm_start(&player, &events, cx);
    quit_at_saved_position(&player, cx);

    let start = restore_and_play(|_| {}, Ok(()), cx);

    assert_resumed("data:application/dash+xml", start);
}

#[gpui_kit::test]
fn a_restored_legacy_track_starts_at_its_saved_position(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    play(&player, &[1], cx);
    confirm_start(&player, &events, cx);
    quit_at_saved_position(&player, cx);
    serve_next_legacy_stream(&server, "HIGH");

    let start = restore_and_play(|player| player.set_can_stream_dash(false), Ok(()), cx);

    assert_resumed("http://localhost/a", start);
}

#[gpui_kit::test]
fn a_restored_downloaded_track_starts_at_its_saved_position(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    love(cx, &server, &[1]);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, &[1]);
    play(&player, &[1], cx);
    confirm_start(&player, &events, cx);
    quit_at_saved_position(&player, cx);

    let start = restore_and_play(|_| {}, Ok(()), cx);

    assert_resumed("appsrc://1", start);
}

#[gpui_kit::test]
fn a_restored_file_that_does_not_start_streams_from_its_saved_position(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    love(cx, &server, &[1]);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, &[1]);
    play(&player, &[1], cx);
    confirm_start(&player, &events, cx);
    quit_at_saved_position(&player, cx);

    let start = restore_and_play(|_| {}, Err("playback failed".into()), cx);

    let [file, stream] = start.plays.as_slice() else {
        panic!("expected two plays, got {:?}", start.plays);
    };
    assert_played_from_saved_position(file, "appsrc://1");
    assert_played_from_saved_position(stream, "data:application/dash+xml");
    assert_eq!(start.positions, [SAVED_SECS; 4]);
}

#[gpui_kit::test]
fn a_file_that_fails_mid_track_continues_from_the_network_at_its_position(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    let cx = start_with_file(&server, &player, cx);
    finish_start(&player, &events, Ok(()), cx);
    player.update(cx, |player, cx| player.force_position(SAVED_SECS, true, cx));
    let play_count = list_plays(cx).len();

    fail_playback("playback_error", &events, cx);

    wait_until(cx, |cx| list_plays(cx).len() > play_count);
    let play = list_plays(cx).pop().unwrap();
    let AudioCall::Play { uri, start_secs } = play else {
        unreachable!();
    };
    assert!(uri.starts_with("data:application/dash+xml"), "played {uri}");
    assert_eq!(start_secs, Some(SAVED_SECS));
    player.read_with(cx, |player, _| {
        assert_eq!(player.position_secs(), SAVED_SECS)
    });
}

#[gpui_kit::test]
fn a_seek_before_play_moves_the_restored_start(cx: &mut TestAppContext) {
    const SEEK_SECS: f32 = 42.;
    let _server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    play(&player, &[1], cx);
    confirm_start(&player, &events, cx);
    quit_at_saved_position(&player, cx);
    let (_events, receiver) = unbounded_channel();
    let player = cx.new(|cx| Player::new(receiver, 1., "LOSSLESS".into(), false, cx));
    player.update(cx, |player, cx| {
        player.restore(cx);
        player.seek(SEEK_SECS, cx);
    });
    cx.executor().advance_clock(Duration::from_secs(2));
    wait_until(cx, |cx| {
        read_saved_position(cx) == Some(f64::from(SEEK_SECS))
    });
    let play_count = list_plays(cx).len();

    player.update(cx, |player, cx| player.toggle_play(cx));

    wait_until(cx, |cx| list_plays(cx).len() > play_count);
    let Some(AudioCall::Play { start_secs, .. }) = list_plays(cx).pop() else {
        unreachable!();
    };
    assert_eq!(start_secs, Some(SEEK_SECS));
    player.read_with(cx, |player, _| {
        assert_eq!(player.position_secs(), SEEK_SECS)
    });
}
