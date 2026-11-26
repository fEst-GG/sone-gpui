use std::time::Duration;

use gpui_kit::{point, px, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use serde_json::json;

use super::tests::{measure_sidebar_width, open_sidebar, store_playlists};
use crate::collection::Library;

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn read_preference(cx: &mut VisualTestContext, key: &'static str) -> Option<serde_json::Value> {
    cx.update(|_, cx| {
        let collection = Library::global(cx).read(cx).collection().clone();
        collection.store().preference(key).unwrap()
    })
}

fn drag_edge_to(cx: &mut VisualTestContext, x: f32) {
    let edge = cx.debug_bounds("sidebar-edge").expect("edge").center();
    cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
    for step in 1..=4 {
        let position = point(edge.x + (px(x) - edge.x) * (step as f32 / 4.), edge.y);
        cx.simulate_mouse_move(position, Some(MouseButton::Left), Modifiers::default());
    }
    cx.simulate_mouse_up(
        point(px(x), edge.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn the_enlarge_button_toggles_the_wide_list_and_remembers_the_width(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &["A".into()]));
    assert!(cx.debug_bounds("library-column-headers").is_none());
    assert!(cx.debug_bounds("library-fullscreen").is_none());

    click(cx, "library-enlarge");

    assert_eq!(measure_sidebar_width(cx), 560.);
    assert!(cx.debug_bounds("library-column-headers").is_some());
    assert!(cx.debug_bounds("library-fullscreen").is_some());
    assert_eq!(read_preference(cx, "sidebar-width"), Some(json!(560.)));

    click(cx, "library-enlarge");
    assert_eq!(measure_sidebar_width(cx), 280.);
    assert!(cx.debug_bounds("library-column-headers").is_none());
}

#[gpui_kit::test]
fn reopening_the_collapsed_library_restores_the_last_width(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    click(cx, "library-enlarge");
    click(cx, "library-collapse");
    assert_eq!(measure_sidebar_width(cx), 60.);
    assert!(cx.debug_bounds("library-enlarge").is_none());

    click(cx, "library-collapse");

    assert_eq!(measure_sidebar_width(cx), 560.);
}

#[gpui_kit::test]
fn dragging_the_edge_sets_the_width_and_snaps_to_collapsed(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});

    drag_edge_to(cx, 400.);
    assert_eq!(measure_sidebar_width(cx), 400.);
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert_eq!(read_preference(cx, "sidebar-width"), Some(json!(400.)));

    drag_edge_to(cx, 100.);
    assert_eq!(measure_sidebar_width(cx), 60.);
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert_eq!(read_preference(cx, "sidebar-collapsed"), Some(json!(true)));

    drag_edge_to(cx, 300.);
    assert_eq!(measure_sidebar_width(cx), 300.);
}

#[gpui_kit::test]
fn fullscreen_takes_the_library_out_of_the_sidebar(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &["A".into()]));
    click(cx, "library-enlarge");

    click(cx, "library-fullscreen");

    assert_eq!(measure_sidebar_width(cx), 60.);
    assert!(cx.debug_bounds("sidebar-playlist-p0").is_none());
    assert!(cx.debug_bounds("sidebar-edge").is_none());
}

#[gpui_kit::test]
fn a_second_drag_from_the_moved_edge_still_snaps_to_collapsed(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});

    drag_edge_to(cx, 200.);
    assert_eq!(measure_sidebar_width(cx), 240.);
    let edge = cx.debug_bounds("sidebar-edge").unwrap();
    assert!(
        edge.right() >= px(238.) && edge.left() > px(230.),
        "{edge:?}"
    );

    drag_edge_to(cx, 50.);

    assert_eq!(measure_sidebar_width(cx), 60.);
}

#[gpui_kit::test]
fn the_edge_follows_the_width_through_a_slow_drag(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    let edge = cx.debug_bounds("sidebar-edge").unwrap().center();
    cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());

    let mut x = f32::from(edge.x);
    while x > 20. {
        x -= 7.;
        cx.simulate_mouse_move(
            point(px(x), edge.y),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    cx.simulate_mouse_up(
        point(px(x), edge.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.run_until_parked();

    assert_eq!(measure_sidebar_width(cx), 60.);
}
