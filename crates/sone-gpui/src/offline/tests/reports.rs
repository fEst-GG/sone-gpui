use super::playback::{finish_start, make_connected_player, play, start_with_file};
use super::{
    cut_connection, enable, love, make_player, open_favorites, restore_connection, wait_until_ready,
};
use crate::collection::test_support::{connect_library, serve_next_stream, wait_until};
use crate::playback::AudioEvent;
use crate::reports::test_support::{attach_live_reports, disable_gapless, LiveReports};
use gpui_kit::{TestAppContext, VisualTestContext};
use sone_store::OfflineCollection;

const LISTENED_SECS: u64 = 40;

fn finish_track(
    events: &tokio::sync::mpsc::UnboundedSender<AudioEvent>,
    cx: &mut VisualTestContext,
) {
    let event = AudioEvent::Pipeline {
        name: "track-finished".into(),
        payload: "null".into(),
    };
    events.send(event).unwrap();
    cx.run_until_parked();
}

fn list_played_secs(live: &LiveReports) -> Vec<f64> {
    let plays = live.store.offline_plays().unwrap();
    plays
        .iter()
        .map(|stored| stored.progress.played_secs)
        .collect()
}

#[gpui_kit::test]
fn a_file_played_with_a_connection_is_reported_live_and_leaves_no_row(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    disable_gapless(&player, cx);
    let live = attach_live_reports(&player, cx);
    let cx = start_with_file(&server, &player, cx);
    finish_start(&player, &events, Ok(()), cx);
    live.settle(cx);
    assert_eq!(live.store.offline_play_count().unwrap(), 0);

    live.clock.advance(LISTENED_SECS);
    finish_track(&events, cx);

    wait_until(cx, |cx| live.queued_count(cx) == 1);
    assert_eq!(live.store.offline_play_count().unwrap(), 0);
}

#[gpui_kit::test]
fn a_file_played_without_a_connection_is_kept_until_the_connection_returns(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    disable_gapless(&player, cx);
    let live = attach_live_reports(&player, cx);
    let cx = start_with_file(&server, &player, cx);
    cut_connection(cx);

    finish_start(&player, &events, Ok(()), cx);
    live.settle(cx);
    assert_eq!(live.store.offline_play_count().unwrap(), 1);
    live.clock.advance(LISTENED_SECS);
    player.update(cx, |player, cx| player.stop(cx));
    live.settle(cx);
    assert_eq!(list_played_secs(&live), [LISTENED_SECS as f64]);
    assert_eq!(live.queued_count(cx), 0);

    restore_connection(cx);

    wait_until(cx, |cx| live.queued_count(cx) == 1);
    wait_until(cx, |_| live.store.offline_play_count().unwrap() == 0);
}

#[gpui_kit::test]
fn an_offline_play_cut_short_by_quitting_keeps_its_row(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    disable_gapless(&player, cx);
    let live = attach_live_reports(&player, cx);
    let window_cx = start_with_file(&server, &player, cx);
    cut_connection(window_cx);
    finish_start(&player, &events, Ok(()), window_cx);
    live.settle(window_cx);
    live.clock.advance(LISTENED_SECS);

    cx.quit();

    assert_eq!(list_played_secs(&live), [LISTENED_SECS as f64]);
}

#[gpui_kit::test]
fn an_offline_play_under_thirty_seconds_leaves_no_row(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    disable_gapless(&player, cx);
    let live = attach_live_reports(&player, cx);
    let cx = start_with_file(&server, &player, cx);
    cut_connection(cx);
    finish_start(&player, &events, Ok(()), cx);
    live.settle(cx);
    live.clock.advance(20);

    player.update(cx, |player, cx| player.stop(cx));

    live.settle(cx);
    assert_eq!(live.store.offline_play_count().unwrap(), 0);
    assert_eq!(live.queued_count(cx), 0);
}

#[gpui_kit::test]
fn a_streamed_play_is_reported_live_and_leaves_no_row(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    disable_gapless(&player, cx);
    let live = attach_live_reports(&player, cx);
    let cx = cx.add_empty_window();
    serve_next_stream(&server);
    play(&player, &[1], cx);
    finish_start(&player, &events, Ok(()), cx);
    live.settle(cx);

    live.clock.advance(LISTENED_SECS);
    finish_track(&events, cx);

    wait_until(cx, |cx| live.queued_count(cx) == 1);
    assert_eq!(live.store.offline_play_count().unwrap(), 0);
}

#[gpui_kit::test]
fn an_offline_play_saves_its_progress_while_it_plays(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    disable_gapless(&player, cx);
    let live = attach_live_reports(&player, cx);
    let cx = start_with_file(&server, &player, cx);
    cut_connection(cx);
    finish_start(&player, &events, Ok(()), cx);
    live.settle(cx);

    live.clock.advance(12);
    player.update(cx, |player, cx| player.apply_polled_position(12., cx));
    live.settle(cx);

    assert_eq!(list_played_secs(&live), [12.]);
}

#[gpui_kit::test]
fn a_play_that_outlasts_the_outage_is_sent_when_it_ends(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    disable_gapless(&player, cx);
    let live = attach_live_reports(&player, cx);
    let cx = start_with_file(&server, &player, cx);
    cut_connection(cx);
    finish_start(&player, &events, Ok(()), cx);
    live.settle(cx);
    live.clock.advance(LISTENED_SECS);
    restore_connection(cx);
    live.settle(cx);
    assert_eq!(live.store.offline_play_count().unwrap(), 1);

    player.update(cx, |player, cx| player.stop(cx));

    wait_until(cx, |cx| live.queued_count(cx) == 1);
    wait_until(cx, |_| live.store.offline_play_count().unwrap() == 0);
}

#[gpui_kit::test]
fn an_offline_play_closed_by_a_gapless_advance_is_sent_once_the_connection_is_back(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    disable_gapless(&player, cx);
    let live = attach_live_reports(&player, cx);
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    love(cx, &server, &[1, 2]);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, &[1, 2]);
    play(&player, &[1, 2], cx);
    cut_connection(cx);
    finish_start(&player, &events, Ok(()), cx);
    live.settle(cx);
    live.clock.advance(LISTENED_SECS);
    restore_connection(cx);
    live.settle(cx);

    let qid = player.read_with(cx, |player, _| player.model().context()[0].qid);
    let payload = format!(r#"{{"trackId":2,"qid":"{qid}"}}"#);
    let advanced = AudioEvent::Pipeline {
        name: "track-advanced".into(),
        payload,
    };
    events.send(advanced).unwrap();
    cx.run_until_parked();

    wait_until(cx, |cx| live.queued_count(cx) == 1);
    wait_until(cx, |_| live.store.offline_play_count().unwrap() == 0);
}
