use gpui_kit::{point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext};

use super::layout_class::{open_playing_layout, resize};
use super::short_window::{draw, scroll, show_offline_status};
use crate::collection::test_support::sync_library;
use crate::navigation::store_playlists;

const PLAYLIST_COUNT: usize = 60;

fn open_long_library(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let titles: Vec<String> = (0..PLAYLIST_COUNT)
        .map(|index| format!("Playlist {index}"))
        .collect();
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, 1240., 380.);
    show_offline_status(cx);
    sync_library(cx, |store| store_playlists(store, &titles));
    draw(cx);
    cx
}

fn scroll_lines(
    cx: &mut VisualTestContext,
    position: gpui_kit::Point<gpui_kit::Pixels>,
    x: f32,
    y: f32,
) {
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(x, y)),
        ..Default::default()
    });
    draw(cx);
}

fn left_of(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
    f32::from(cx.debug_bounds(selector).expect(selector).left())
}

fn top_of(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
    f32::from(cx.debug_bounds(selector).expect(selector).top())
}

fn scroll_column_to_end(cx: &mut VisualTestContext) {
    let nav = cx.debug_bounds("nav-home").unwrap();
    scroll(cx, nav.center(), 0., -2000.);
}

#[gpui_kit::test]
fn a_long_library_scrolls_inside_its_list_in_a_short_window(cx: &mut TestAppContext) {
    let cx = open_long_library(cx);
    let sidebar = cx.debug_bounds("sidebar").unwrap();
    let list = cx.debug_bounds("library-list").unwrap();
    assert!(
        list.size.height < sidebar.size.height,
        "{list:?} {sidebar:?}"
    );

    scroll_column_to_end(cx);
    let status = cx.debug_bounds("offline-status").unwrap();
    assert!(
        status.bottom() <= sidebar.bottom(),
        "{status:?} {sidebar:?}"
    );

    let list = cx.debug_bounds("library-list").unwrap();
    let nav_center = cx.debug_bounds("nav-home").unwrap().center();
    scroll(cx, nav_center, 0., 20.);
    let (nav, row) = (top_of(cx, "nav-home"), top_of(cx, "sidebar-playlist-p0"));
    scroll_lines(cx, list.center(), 0., -3.);
    assert_eq!(top_of(cx, "nav-home"), nav);
    scroll(cx, list.center(), 0., -40.);
    assert!(top_of(cx, "sidebar-playlist-p0") < row);
    assert_eq!(top_of(cx, "nav-home"), nav);
}

#[gpui_kit::test]
fn a_horizontal_wheel_over_the_chips_leaves_the_column_alone(cx: &mut TestAppContext) {
    let cx = open_long_library(cx);
    let chip = cx.debug_bounds("library-chip-playlists").unwrap();
    let (nav, last) = (
        top_of(cx, "nav-home"),
        left_of(cx, "library-chip-downloaded"),
    );
    scroll_lines(cx, chip.center(), -3., 0.);
    assert_eq!(top_of(cx, "nav-home"), nav);
    assert!(left_of(cx, "library-chip-downloaded") < last);
}

#[gpui_kit::test]
fn a_list_at_its_top_hands_the_wheel_to_the_column(cx: &mut TestAppContext) {
    let cx = open_long_library(cx);
    scroll_column_to_end(cx);
    let list = cx.debug_bounds("library-list").unwrap();
    let before = top_of(cx, "nav-home");
    scroll(cx, list.center(), 0., 20.);
    let after_pixels = top_of(cx, "nav-home");
    assert!(after_pixels > before);
    scroll_lines(cx, list.center(), 0., 3.);
    assert!(top_of(cx, "nav-home") > after_pixels);
}
