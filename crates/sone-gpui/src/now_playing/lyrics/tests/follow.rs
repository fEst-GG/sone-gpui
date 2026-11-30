use std::time::Duration;

use gpui_kit::{px, TestAppContext, VisualTestContext};

use super::behavior::read_roles;
use super::{make_lyrics_body, open_lyrics, play_at, tick_at, wait_for_content, Harness};
use crate::collection::test_support::wait_until;
use crate::now_playing::test_support::{advance_and_draw, draw};
use crate::playback::notification_tests::count_notifications;

fn long_body() -> String {
    let names: Vec<String> = (0..40)
        .map(|index| format!("Line number {index}"))
        .collect();
    let lines: Vec<(f32, &str)> = names
        .iter()
        .enumerate()
        .map(|(index, name)| (index as f32 * 4. + 1., name.as_str()))
        .collect();
    make_lyrics_body(&lines, None, Some("Musixmatch"), false)
}

fn open_long(cx: &mut TestAppContext) -> (Harness, &mut VisualTestContext) {
    let (harness, cx) = open_lyrics(cx, 200, long_body(), 700., |_, _| {});
    wait_for_content(cx);
    (harness, cx)
}

fn read_top(harness: &Harness, cx: &mut VisualTestContext) -> f32 {
    harness
        .view
        .read_with(cx, |view, _| -f32::from(view.scroll_handle.offset().y))
}

fn read_target_top(harness: &Harness, index: usize, cx: &mut VisualTestContext) -> f32 {
    harness.view.read_with(cx, |view, _| {
        let viewport = view.viewport.height;
        view.layout
            .as_ref()
            .unwrap()
            .compute_scroll_top(index, f32::from(viewport))
    })
}

fn wait_for_top(harness: &Harness, target: f32, cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        (read_top(harness, cx) - target).abs() < 1.
    });
}

#[gpui_kit::test]
fn the_highlight_follows_the_audio_between_two_position_polls(cx: &mut TestAppContext) {
    let (harness, cx) = open_long(cx);
    let polled_at = cx.executor().now();
    harness
        .player
        .update(cx, |player, cx| player.force_position(4.9, true, cx));
    tick_at(&harness, polled_at, cx);
    assert_eq!(harness.view.read_with(cx, |view, _| view.active), Some(0));

    tick_at(&harness, polled_at + Duration::from_millis(150), cx);

    assert_eq!(harness.view.read_with(cx, |view, _| view.active), Some(1));
}

#[gpui_kit::test]
fn a_polled_position_moves_the_clock_before_the_next_tick(cx: &mut TestAppContext) {
    let (harness, cx) = open_long(cx);
    play_at(&harness, 1., cx);

    let count = count_notifications(&harness.view, cx, |cx| {
        harness
            .player
            .update(cx, |player, cx| player.apply_polled_position(20., cx))
    });

    assert_eq!(count, 0);
    let now = cx.executor().now();
    let position_secs = harness
        .view
        .read_with(cx, |view, _| view.clock.position_secs(now));
    assert!(position_secs >= 20., "{position_secs}");
}

#[gpui_kit::test]
fn a_paused_player_keeps_the_highlight_where_it_was(cx: &mut TestAppContext) {
    let (harness, cx) = open_long(cx);
    play_at(&harness, 9.5, cx);
    harness
        .player
        .update(cx, |player, cx| player.force_position(9.5, false, cx));

    tick_at(&harness, cx.executor().now() + Duration::from_secs(30), cx);

    assert_eq!(harness.view.read_with(cx, |view, _| view.active), Some(2));
}

#[gpui_kit::test]
fn a_seek_moves_the_highlight_even_while_paused(cx: &mut TestAppContext) {
    let (harness, cx) = open_long(cx);
    harness
        .player
        .update(cx, |player, cx| player.force_position(0., false, cx));

    harness
        .player
        .update(cx, |player, cx| player.seek(30.5, cx));
    cx.run_until_parked();

    assert_eq!(harness.view.read_with(cx, |view, _| view.active), Some(7));
}

#[gpui_kit::test]
fn a_position_that_jumps_back_to_the_start_clears_the_highlight(cx: &mut TestAppContext) {
    let (harness, cx) = open_long(cx);
    play_at(&harness, 100., cx);
    assert_eq!(harness.view.read_with(cx, |view, _| view.active), Some(24));

    play_at(&harness, 0.2, cx);

    assert_eq!(harness.view.read_with(cx, |view, _| view.active), None);
    assert!(read_roles(&harness, cx)
        .iter()
        .all(|role| *role == "upcoming"));
}

#[gpui_kit::test]
fn the_active_line_is_scrolled_to_the_center_of_the_column(cx: &mut TestAppContext) {
    let (harness, cx) = open_long(cx);
    assert_eq!(read_top(&harness, cx), 0.);

    play_at(&harness, 61., cx);
    draw(cx);

    let target = read_target_top(&harness, 15, cx);
    assert!(target > 100.);
    wait_for_top(&harness, target, cx);
}

#[gpui_kit::test]
fn scrolling_by_hand_stops_the_following_and_shows_the_sync_button(cx: &mut TestAppContext) {
    let (harness, cx) = open_long(cx);
    play_at(&harness, 21., cx);
    let target = read_target_top(&harness, 5, cx);
    wait_for_top(&harness, target, cx);
    assert!(cx.debug_bounds("lyrics-sync").is_none());

    harness.view.update(cx, |view, _| {
        view.scroll_handle
            .set_offset(gpui_kit::point(px(0.), px(-(target + 200.))))
    });
    draw(cx);
    assert!(cx.debug_bounds("lyrics-sync").is_some());

    play_at(&harness, 61., cx);
    draw(cx);
    draw(cx);
    assert_eq!(read_top(&harness, cx), target + 200.);
}

#[gpui_kit::test]
fn the_sync_button_and_a_click_on_a_line_resume_the_following(cx: &mut TestAppContext) {
    let (harness, cx) = open_long(cx);
    play_at(&harness, 21., cx);
    wait_for_top(&harness, read_target_top(&harness, 5, cx), cx);
    harness.view.update(cx, |view, _| {
        view.scroll_handle
            .set_offset(gpui_kit::point(px(0.), px(-400.)))
    });
    draw(cx);
    let button = cx.debug_bounds("lyrics-sync").unwrap();

    cx.simulate_click(button.center(), gpui_kit::Modifiers::default());
    draw(cx);

    assert!(cx.debug_bounds("lyrics-sync").is_none());
    wait_for_top(&harness, read_target_top(&harness, 5, cx), cx);

    harness.view.update(cx, |view, _| {
        view.scroll_handle
            .set_offset(gpui_kit::point(px(0.), px(-700.)))
    });
    draw(cx);
    assert!(cx.debug_bounds("lyrics-sync").is_some());
    let line = cx.debug_bounds("lyrics-line-20").unwrap_or_else(|| {
        let top = read_top(&harness, cx);
        panic!("line 20 is not visible at {top}")
    });
    cx.simulate_click(line.center(), gpui_kit::Modifiers::default());
    draw(cx);
    assert!(cx.debug_bounds("lyrics-sync").is_none());
    assert_eq!(harness.view.read_with(cx, |view, _| view.active), Some(20));
}

#[gpui_kit::test]
fn a_seek_to_the_last_polled_position_still_restarts_the_clock(cx: &mut TestAppContext) {
    let (harness, cx) = open_long(cx);
    play_at(&harness, 5.5, cx);
    let now = cx.executor().now();
    harness
        .view
        .update(cx, |view, _| view.clock.reanchor(100., now));

    harness.player.update(cx, |player, cx| player.seek(5.5, cx));
    cx.run_until_parked();

    assert_eq!(harness.view.read_with(cx, |view, _| view.active), Some(1));
}

#[gpui_kit::test]
fn a_change_of_the_window_height_centers_the_active_line_again(cx: &mut TestAppContext) {
    let (harness, cx) = open_long(cx);
    play_at(&harness, 61., cx);
    wait_for_top(&harness, read_target_top(&harness, 15, cx), cx);
    let tall_top = read_top(&harness, cx);

    cx.simulate_resize(gpui_kit::size(px(700.), px(500.)));
    draw(cx);

    let target = read_target_top(&harness, 15, cx);
    assert!((target - tall_top).abs() > 100.);
    wait_for_top(&harness, target, cx);
}

#[gpui_kit::test]
fn a_track_without_a_known_duration_still_highlights_its_lines(cx: &mut TestAppContext) {
    let (harness, cx) = open_long(cx);
    harness.view.update(cx, |view, _| view.duration_secs = 0.);

    play_at(&harness, 5.5, cx);

    assert_eq!(harness.view.read_with(cx, |view, _| view.active), Some(1));
}
