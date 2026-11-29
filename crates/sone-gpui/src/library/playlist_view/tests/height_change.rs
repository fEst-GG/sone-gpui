use std::time::Duration;

use gpui_kit::{point, px, size, TestAppContext, VisualTestContext};

use super::open_playlist;
use crate::redraw::count_renders;
use crate::window_layout::AdaptiveLayout;

fn resize_height(cx: &mut VisualTestContext, height: f32) {
    let viewport = size(px(1200.), px(height));
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
    });
    cx.simulate_resize(viewport);
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn find_row_top(cx: &mut VisualTestContext) -> (&'static str, f32) {
    let selectors = [
        "track-row-20",
        "track-row-21",
        "track-row-22",
        "track-row-23",
        "track-row-24",
        "track-row-25",
        "track-row-26",
        "track-row-27",
    ];
    selectors
        .into_iter()
        .find_map(|selector| {
            let top = f32::from(cx.debug_bounds(selector)?.origin.y);
            (top > 100.).then_some((selector, top))
        })
        .expect("a visible row")
}

#[gpui_kit::test]
fn the_first_visible_row_keeps_its_place_when_the_header_gets_shorter(cx: &mut TestAppContext) {
    let (playlist_view, cx) = open_playlist(cx);
    resize_height(cx, 800.);
    playlist_view.update(cx, |view, cx| {
        view.scroll_handle().set_offset(point(px(0.), px(-1300.)));
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let (selector, top) = find_row_top(cx);

    resize_height(cx, 700.);
    playlist_view.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert_eq!(f32::from(cx.debug_bounds(selector).unwrap().origin.y), top);
}

#[gpui_kit::test]
fn the_header_fades_for_the_duration_and_then_the_frames_stop(cx: &mut TestAppContext) {
    let (playlist_view, cx) = open_playlist(cx);
    resize_height(cx, 800.);
    let view_id = playlist_view.entity_id();
    let count = |cx: &mut VisualTestContext| cx.update(|_, cx| count_renders(view_id, cx));
    let step = |cx: &mut VisualTestContext, millis: u64| {
        cx.executor().advance_clock(Duration::from_millis(millis));
        cx.run_until_parked();
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    };

    resize_height(cx, 700.);
    playlist_view.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let started = count(cx);
    step(cx, 16);
    assert!(count(cx) > started);

    step(cx, 400);
    let settled = count(cx);
    for _ in 0..5 {
        step(cx, 16);
    }
    assert_eq!(count(cx), settled);
}
