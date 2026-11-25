use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::{point, px, size, Styled, TestAppContext};
use serde_json::json;

use super::{open_fixture, open_main_window, saved_geometry, toggle, window_bounds, window_count};
use crate::appearance::ui_font;
use crate::backend::AppState;
use crate::main_window::MainWindow;
use crate::maximized_player::MaximizedPlayer;
use crate::mini_player::geometry::PREFERENCE_KEY;
use crate::mini_player::SAVE_DELAY;

#[gpui_kit::test]
fn the_toggle_opens_and_closes_one_window_and_keeps_the_open_state(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    assert_eq!(window_count(cx), 0);

    toggle(&fixture, cx);
    assert_eq!(window_count(cx), 1);
    assert!(fixture.mini.read_with(cx, |mini, _| mini.is_open()));

    fixture.mini.update(cx, |mini, cx| mini.open(cx));
    assert_eq!(window_count(cx), 1);

    toggle(&fixture, cx);
    assert_eq!(window_count(cx), 0);
    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
}

#[gpui_kit::test]
fn nothing_opens_without_a_track(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[]);
    toggle(&fixture, cx);
    assert_eq!(window_count(cx), 0);
    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
}

#[gpui_kit::test]
fn the_window_opens_where_it_was_saved_and_a_hidden_position_moves_to_the_corner(
    cx: &mut TestAppContext,
) {
    let fixture = open_fixture(cx, &[1]);
    cx.update(|cx| {
        AppState::global(cx)
            .collection
            .store()
            .set_preference(
                PREFERENCE_KEY,
                &json!({ "x": 100, "y": 120, "width": 300, "height": 150 }),
            )
            .unwrap();
    });
    toggle(&fixture, cx);
    let bounds = window_bounds(&fixture, cx);
    assert_eq!(bounds.origin, point(px(100.), px(120.)));
    assert_eq!(bounds.size, size(px(300.), px(150.)));
    toggle(&fixture, cx);

    cx.update(|cx| {
        AppState::global(cx)
            .collection
            .store()
            .set_preference(
                PREFERENCE_KEY,
                &json!({ "x": 90000, "y": 120, "width": 300, "height": 150 }),
            )
            .unwrap();
    });
    fixture.mini.update(cx, |mini, _| mini.geometry = None);
    toggle(&fixture, cx);
    let bounds = window_bounds(&fixture, cx);
    assert!(bounds.origin.x < px(9000.));
    assert_eq!(bounds.size, size(px(300.), px(150.)));
}

#[gpui_kit::test]
fn closing_saves_the_geometry_in_the_format_of_the_web_app_after_a_short_delay(
    cx: &mut TestAppContext,
) {
    let fixture = open_fixture(cx, &[1]);
    assert!(saved_geometry(cx).is_none());
    toggle(&fixture, cx);
    toggle(&fixture, cx);
    cx.executor()
        .advance_clock(SAVE_DELAY + Duration::from_millis(1));
    cx.run_until_parked();

    let saved = saved_geometry(cx).unwrap();
    assert_eq!(saved["width"], json!(372.0));
    assert_eq!(saved["height"], json!(196.0));
    assert!(saved["x"].is_number() && saved["y"].is_number());
}

#[gpui_kit::test]
fn the_window_goes_while_the_maximized_player_is_open_and_comes_back_after(
    cx: &mut TestAppContext,
) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let maximized = cx.update(|cx| MaximizedPlayer::global(cx));

    maximized.update(cx, |state, cx| state.set_open(true, cx));
    cx.run_until_parked();
    assert_eq!(window_count(cx), 0);
    assert!(fixture.mini.read_with(cx, |mini, _| mini.is_open()));

    maximized.update(cx, |state, cx| state.set_open(false, cx));
    cx.run_until_parked();
    assert_eq!(window_count(cx), 1);
    assert!(fixture.mini.read_with(cx, |mini, _| mini.handle.is_some()));
}

#[gpui_kit::test]
fn a_closed_mini_player_stays_closed_after_the_maximized_player(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    let maximized = cx.update(|cx| MaximizedPlayer::global(cx));
    maximized.update(cx, |state, cx| state.set_open(true, cx));
    maximized.update(cx, |state, cx| state.set_open(false, cx));
    cx.run_until_parked();
    assert_eq!(window_count(cx), 0);
    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
}

#[gpui_kit::test]
fn the_window_closes_when_the_queue_ends_with_the_main_window_open(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    open_main_window(&fixture, cx);
    toggle(&fixture, cx);
    assert_eq!(window_count(cx), 2);

    fixture
        .player
        .update(cx, |player, cx| player.end_session(cx));
    cx.run_until_parked();

    assert_eq!(window_count(cx), 1);
    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
}

#[gpui_kit::test]
fn the_window_stays_when_the_queue_ends_with_the_main_window_closed_to_the_tray(
    cx: &mut TestAppContext,
) {
    let fixture = open_fixture(cx, &[1]);
    open_main_window(&fixture, cx);
    toggle(&fixture, cx);
    let main = cx.update(|cx| cx.windows()[0]);
    cx.update(|cx| {
        main.update(cx, |_, window, cx| {
            MainWindow::prepare_close(window, cx);
            window.remove_window();
        })
        .unwrap()
    });
    cx.run_until_parked();
    assert_eq!(window_count(cx), 1);

    fixture
        .player
        .update(cx, |player, cx| player.end_session(cx));
    cx.run_until_parked();

    assert_eq!(window_count(cx), 1);
    assert!(fixture.mini.read_with(cx, |mini, _| mini.is_open()));
}

#[gpui_kit::test]
fn quitting_writes_the_geometry_without_waiting_for_the_delay(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    assert!(saved_geometry(cx).is_none());

    cx.quit();
    cx.run_until_parked();

    assert_eq!(saved_geometry(cx).unwrap()["width"], json!(372.0));
}

#[gpui_kit::test]
fn the_window_root_carries_the_ui_font_fallbacks(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let handle = fixture.mini.read_with(cx, |mini, _| mini.handle.unwrap());
    let fallbacks = cx.update(|cx| {
        handle
            .downcast::<Root>()
            .unwrap()
            .update(cx, |root, _, _| root.style().text.font_fallbacks.clone())
            .unwrap()
    });
    assert_eq!(fallbacks, ui_font().fallbacks);
}
