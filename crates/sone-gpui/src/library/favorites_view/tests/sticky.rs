use std::time::Duration;

use gpui_kit::{
    point, px, size, Bounds, Entity, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext,
};
use tidal_client::tidal_api::FavoriteKind;

use super::{apply_window_size, click, mark_synced, open_harness, settle, store_favorites};
use crate::collection::test_support::open_library;
use crate::library::favorites_view::FavoritesView;

const TRACK_COUNT: u64 = 40;

fn open_long_list(cx: &mut TestAppContext) -> (Entity<FavoritesView>, &mut VisualTestContext) {
    open_library(cx, |store| {
        let rows: Vec<(u64, String, String)> = (1..=TRACK_COUNT)
            .map(|id| {
                (
                    id,
                    format!("Song {id}"),
                    format!("2026-01-{:02}", id % 28 + 1),
                )
            })
            .collect();
        let rows: Vec<(u64, &str, &str)> = rows
            .iter()
            .map(|(id, title, added_at)| (*id, title.as_str(), added_at.as_str()))
            .collect();
        store_favorites(store, FavoriteKind::Track, &rows);
    });
    mark_synced(cx);
    open_harness(cx, true)
}

fn scroll_at(cx: &mut VisualTestContext, position: Point<Pixels>, distance: f32) {
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-distance))),
        ..Default::default()
    });
    settle(cx);
}

fn read_offset(view: &Entity<FavoritesView>, cx: &mut VisualTestContext) -> f32 {
    view.read_with(cx, |view, _| {
        -f32::from(view.scroll_handle.base_handle().offset().y)
    })
}

fn read_sticky_header(cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds("sticky-header")
}

fn is_inside(cx: &mut VisualTestContext, selector: &'static str, area: Bounds<Pixels>) -> bool {
    let bounds = cx.debug_bounds(selector).expect(selector);
    area.contains(&bounds.origin) && bounds.bottom() <= area.bottom()
}

#[gpui_kit::test]
fn the_sticky_header_shows_once_the_header_controls_scroll_away(cx: &mut TestAppContext) {
    let (_, cx) = open_long_list(cx);
    let cases = [((1400., 1000.), 200., true), ((620., 680.), 100., false)];
    for ((width, height), short_distance, is_desktop) in cases {
        apply_window_size(cx, width, height);
        cx.simulate_resize(size(px(width), px(height)));
        settle(cx);
        let position = point(px(width / 2.), px(height / 2.));
        assert!(read_sticky_header(cx).is_none(), "{width}: at the top");

        scroll_at(cx, position, short_distance);
        assert!(
            read_sticky_header(cx).is_none(),
            "{width}: controls in view"
        );

        scroll_at(cx, position, 400.);
        let bar = read_sticky_header(cx).expect("the sticky header after scrolling");
        assert!(is_inside(cx, "filter-input", bar), "{width}: filter");
        assert!(is_inside(cx, "favorites-Tracks", bar), "{width}: tabs");
        assert!(is_inside(cx, "favorites-bar-play", bar), "{width}: play");
        assert_eq!(
            cx.debug_bounds("favorites-bar-shuffle").is_some(),
            is_desktop,
            "{width}: shuffle"
        );

        scroll_at(cx, position, -2000.);
        assert!(read_sticky_header(cx).is_none(), "{width}: back at the top");
    }
}

#[gpui_kit::test]
fn the_column_header_stays_under_the_sticky_header(cx: &mut TestAppContext) {
    let (_, cx) = open_long_list(cx);

    scroll_at(cx, point(px(700.), px(600.)), 600.);

    let bar = read_sticky_header(cx).expect("the sticky header");
    assert!(is_inside(cx, "sort-Name", bar));
}

#[gpui_kit::test]
fn a_wheel_over_the_sticky_header_scrolls_the_list(cx: &mut TestAppContext) {
    let (view, cx) = open_long_list(cx);
    scroll_at(cx, point(px(700.), px(600.)), 600.);
    let bar = read_sticky_header(cx).expect("the sticky header");

    scroll_at(cx, bar.center(), 100.);

    assert_eq!(read_offset(&view, cx), 700.);
}

#[gpui_kit::test]
fn the_filter_keeps_its_text_and_focus_across_the_sticky_header(cx: &mut TestAppContext) {
    let (view, cx) = open_long_list(cx);
    let position = point(px(700.), px(600.));
    click(cx, "filter-input");
    cx.simulate_input("so");

    scroll_at(cx, position, 600.);
    assert!(read_sticky_header(cx).is_some());
    cx.simulate_input("ng");
    scroll_at(cx, position, -600.);
    assert!(read_sticky_header(cx).is_none());
    cx.simulate_input(" 4");
    scroll_at(cx, position, 600.);
    assert!(read_sticky_header(cx).is_some());

    cx.executor().advance_clock(Duration::from_millis(400));
    settle(cx);
    settle(cx);
    assert!(
        read_sticky_header(cx).is_none(),
        "two matches fit without scrolling"
    );
    cx.simulate_input("0");

    let text = view.read_with(cx, |view, cx| view.filter.read(cx).text(cx));
    assert_eq!(text, "song 40");
}
