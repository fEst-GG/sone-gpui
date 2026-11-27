use gpui_kit::{px, size, TestAppContext, VisualTestContext};
use serde_json::json;

use super::{forty_tracks, load_album, open_focused_album};
use crate::pages::test_support::{is_inside, scroll_page_at, scroll_page_by as scroll_by};
use crate::window_layout::AdaptiveLayout;

fn open_long_album(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let (view, _, cx) = open_focused_album(cx, 999);
    load_album(&view, forty_tracks(), cx);
    cx
}

#[gpui_kit::test]
fn the_sticky_header_shows_once_the_album_controls_scroll_away(cx: &mut TestAppContext) {
    let cx = open_long_album(cx);
    assert!(cx.debug_bounds("sticky-header").is_none(), "at the top");

    scroll_by(cx, 200.);
    assert!(
        cx.debug_bounds("sticky-header").is_none(),
        "controls in view"
    );

    scroll_by(cx, 400.);
    let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
    assert!(is_inside(cx, "album-bar-play", bar), "play");
    assert!(is_inside(cx, "album-bar-shuffle", bar), "shuffle");
    assert!(is_inside(cx, "track-header", bar), "column header");

    scroll_by(cx, -2000.);
    assert!(
        cx.debug_bounds("sticky-header").is_none(),
        "back at the top"
    );
}

#[gpui_kit::test]
fn the_sticky_controls_fit_each_layout_class(cx: &mut TestAppContext) {
    let cx = open_long_album(cx);
    let cases = [
        (
            (1400., 900.),
            ["album-bar-shuffle", "playlist-Download", "album-bar-Share"],
        ),
        (
            (1000., 800.),
            ["album-bar-shuffle", "playlist-Download", ""],
        ),
        ((620., 680.), ["", "", ""]),
    ];
    for ((width, height), expected) in cases {
        let viewport = size(px(width), px(height));
        cx.update(|_, cx| {
            AdaptiveLayout::global(cx)
                .update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
        });
        cx.simulate_resize(viewport);
        scroll_by(cx, -5000.);
        scroll_by(cx, 600.);

        let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
        assert!(is_inside(cx, "album-bar-play", bar), "{width}: play");
        assert!(is_inside(cx, "album-bar-More", bar), "{width}: more");
        let shown =
            ["album-bar-shuffle", "playlist-Download", "album-bar-Share"].map(|selector| match cx
                .debug_bounds(selector)
            {
                Some(bounds) if bar.contains(&bounds.origin) => selector,
                _ => "",
            });
        assert_eq!(shown, expected, "{width}");
        assert_eq!(
            cx.debug_bounds("track-header")
                .is_some_and(|header| bar.contains(&header.origin)),
            width > 760.,
            "{width}: column header"
        );
    }
}

#[gpui_kit::test]
fn a_wheel_over_the_sticky_header_scrolls_the_page(cx: &mut TestAppContext) {
    let (view, handle, cx) = open_focused_album(cx, 999);
    load_album(&view, forty_tracks(), cx);
    scroll_by(cx, 600.);
    let bar = cx.debug_bounds("sticky-header").expect("the sticky header");

    scroll_page_at(cx, bar.center(), 100.);

    assert_eq!(handle.offset().y, px(-700.));
}

#[gpui_kit::test]
fn the_column_header_is_pinned_only_once_the_one_in_the_list_is_under_the_bar(
    cx: &mut TestAppContext,
) {
    for volumes in [1, 2] {
        let (view, _, cx) = open_focused_album(cx, 999);
        let tracks: Vec<_> = (1..=40)
            .map(|id| {
                json!({
                    "id": id,
                    "title": format!("Song {id}"),
                    "duration": 60,
                    "volumeNumber": 1 + id % volumes,
                })
            })
            .collect();
        load_album(
            &view,
            json!({ "album": { "id": 5, "title": "Discovery" }, "tracks": tracks }),
            cx,
        );
        while cx.debug_bounds("sticky-header").is_none() {
            scroll_by(cx, 8.);
        }

        let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
        let header = cx.debug_bounds("track-header").expect("a column header");
        assert!(
            header.top() >= bar.bottom(),
            "{volumes}: {header:?} {bar:?}"
        );
        loop {
            let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
            if is_inside(cx, "track-header", bar) {
                break;
            }
            scroll_by(cx, 8.);
        }
        let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
        let header = cx.debug_bounds("track-header").expect("a column header");
        assert_eq!(header.top(), bar.top() + px(64.), "{volumes}");
    }
}
