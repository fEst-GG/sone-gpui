use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::{px, size, Decorations, Styled, TestAppContext, Tiling};
use serde_json::json;

use super::{
    open_fixture, read_main_handle, read_window_title, saved_geometry, toggle, view_of,
    window_bounds, window_count,
};
use crate::backend::AppState;
use crate::main_window::MainWindow;
use crate::maximized_player::MaximizedPlayer;
use crate::mini_player::geometry::PREFERENCE_KEY;
use crate::mini_player::SAVE_DELAY;

pub(super) fn read_root_background(cx: &mut TestAppContext) -> Option<gpui_kit::Fill> {
    let handle = read_main_handle(cx);
    cx.update(|cx| {
        handle
            .downcast::<Root>()
            .unwrap()
            .update(cx, |root, _, _| root.style().background.clone())
            .unwrap()
    })
}

pub(super) fn shows_the_mini_player(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| {
        let root_view = MainWindow::view(cx).unwrap();
        root_view.read(cx).mini_view().is_some()
    })
}

#[gpui_kit::test]
fn the_toggle_turns_the_one_window_into_the_mini_player_and_back(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    assert_eq!(window_count(cx), 1);

    toggle(&fixture, cx);
    assert_eq!(window_count(cx), 1);
    assert!(fixture.mini.read_with(cx, |mini, _| mini.is_open()));
    assert!(shows_the_mini_player(cx));
    assert_eq!(read_window_title(cx).as_deref(), Some("SONE Miniplayer"));
    assert!(read_root_background(cx).is_some());

    fixture.mini.update(cx, |mini, cx| mini.open(cx));
    cx.run_until_parked();
    assert_eq!(window_count(cx), 1);

    toggle(&fixture, cx);
    assert_eq!(window_count(cx), 1);
    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
    assert!(!shows_the_mini_player(cx));
    assert_eq!(read_window_title(cx).as_deref(), Some("SONE"));
    assert!(read_root_background(cx).is_none());
}

#[gpui_kit::test]
fn nothing_changes_without_a_track(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[]);
    toggle(&fixture, cx);
    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
    assert!(!shows_the_mini_player(cx));
    assert_ne!(read_window_title(cx).as_deref(), Some("SONE Miniplayer"));
}

#[gpui_kit::test]
fn the_window_takes_the_saved_size_and_gets_the_main_size_back(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    let main_size = window_bounds(cx).size;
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
    assert_eq!(window_bounds(cx).size, size(px(300.), px(150.)));

    toggle(&fixture, cx);
    assert_eq!(window_bounds(cx).size, main_size);
}

#[gpui_kit::test]
fn leaving_saves_the_geometry_in_the_format_of_the_web_app_after_a_short_delay(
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
    assert_eq!(saved["width"], json!(370.0));
    assert_eq!(saved["height"], json!(195.0));
    assert!(saved["x"].is_number() && saved["y"].is_number());
}

#[gpui_kit::test]
fn the_maximized_player_does_not_open_over_the_mini_player(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let maximized = cx.update(|cx| MaximizedPlayer::global(cx));

    maximized.update(cx, |state, cx| state.set_open(true, cx));
    cx.run_until_parked();

    assert!(!maximized.read_with(cx, |state, _| state.is_open()));
    assert!(shows_the_mini_player(cx));
    assert_eq!(read_window_title(cx).as_deref(), Some("SONE Miniplayer"));
}

#[gpui_kit::test]
fn a_closed_mini_player_stays_closed_after_the_maximized_player(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    let maximized = cx.update(|cx| MaximizedPlayer::global(cx));
    maximized.update(cx, |state, cx| state.set_open(true, cx));
    maximized.update(cx, |state, cx| state.set_open(false, cx));
    cx.run_until_parked();
    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
    assert!(!shows_the_mini_player(cx));
}

#[gpui_kit::test]
fn the_mini_player_stays_when_the_queue_ends(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);

    fixture
        .player
        .update(cx, |player, cx| player.end_session(cx));
    cx.run_until_parked();

    assert_eq!(window_count(cx), 1);
    assert!(fixture.mini.read_with(cx, |mini, _| mini.is_open()));
    assert!(shows_the_mini_player(cx));
}

#[gpui_kit::test]
fn quitting_writes_the_geometry_without_waiting_for_the_delay(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    assert!(saved_geometry(cx).is_none());

    cx.quit();
    cx.run_until_parked();

    assert_eq!(saved_geometry(cx).unwrap()["width"], json!(370.0));
}

#[gpui_kit::test]
fn a_size_the_user_gives_the_mini_player_is_saved(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let handle = read_main_handle(cx);

    cx.simulate_window_resize(handle, size(px(400.), px(220.)));
    cx.executor()
        .advance_clock(SAVE_DELAY + Duration::from_millis(1));
    cx.run_until_parked();

    assert_eq!(saved_geometry(cx).unwrap()["width"], json!(400.0));
}

#[gpui_kit::test]
fn a_size_from_tiling_is_not_saved(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    let handle = read_main_handle(cx);
    let tiled_decorations = Decorations::Client {
        tiling: Tiling::tiled(),
    };
    cx.simulate_window_decorations_change(handle, tiled_decorations);
    toggle(&fixture, cx);

    cx.simulate_window_resize(handle, size(px(2558.), px(1398.)));
    toggle(&fixture, cx);
    cx.executor()
        .advance_clock(SAVE_DELAY + Duration::from_millis(1));
    cx.run_until_parked();

    assert!(saved_geometry(cx).is_none());
}

#[gpui_kit::test]
fn the_mini_player_does_not_open_under_the_maximized_player(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    let maximized = cx.update(|cx| MaximizedPlayer::global(cx));
    maximized.update(cx, |state, cx| state.set_open(true, cx));
    cx.run_until_parked();

    toggle(&fixture, cx);
    maximized.update(cx, |state, cx| state.set_open(false, cx));
    cx.run_until_parked();

    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
    assert!(!shows_the_mini_player(cx));
}

#[gpui_kit::test]
fn a_mini_view_still_alive_after_leaving_does_not_save_the_main_size(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let _view = view_of(&fixture, cx);

    toggle(&fixture, cx);
    cx.executor()
        .advance_clock(SAVE_DELAY + Duration::from_millis(1));
    cx.run_until_parked();

    assert_eq!(saved_geometry(cx).unwrap()["width"], json!(370.0));
}
