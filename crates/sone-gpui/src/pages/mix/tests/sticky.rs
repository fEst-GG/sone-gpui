use gpui_kit::{px, size, AppContext, ScrollHandle, TestAppContext, VisualTestContext};
use serde_json::json;

use super::super::MixView;
use crate::collection::test_support::{connect_library, wait_until};
use crate::pages::loading::LoadState;
use crate::pages::test_support::{
    is_inside, open_player, open_scrolling_page, scroll_page_by as scroll_by,
};
use crate::pages::PageScroll;
use crate::window_layout::AdaptiveLayout;

fn open_long_mix(cx: &mut TestAppContext) -> &mut VisualTestContext {
    connect_library(cx, |_| {});
    let player = open_player(cx);
    let handle = ScrollHandle::new();
    let view =
        cx.new(|cx| MixView::new("mix-1".into(), None, player, PageScroll(handle.clone()), cx));
    let cx = open_scrolling_page(cx, view.clone().into(), handle);
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    let tracks: Vec<_> = (1..=40)
        .map(|id| json!({ "id": id, "title": format!("Song {id}"), "duration": 60 }))
        .collect();
    view.update(cx, |view, cx| {
        view.apply(Ok(json!({ "title": "Daily Mix", "tracks": tracks })), cx)
    });
    for _ in 0..4 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
    }
    cx
}

#[gpui_kit::test]
fn the_sticky_header_shows_once_the_mix_controls_scroll_away(cx: &mut TestAppContext) {
    let cx = open_long_mix(cx);
    assert!(cx.debug_bounds("sticky-header").is_none(), "at the top");

    scroll_by(cx, 200.);
    assert!(
        cx.debug_bounds("sticky-header").is_none(),
        "controls in view"
    );

    scroll_by(cx, 400.);
    let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
    assert!(is_inside(cx, "mix-bar-play", bar), "play");
    assert!(is_inside(cx, "mix-bar-shuffle", bar), "shuffle");
    assert!(is_inside(cx, "track-header", bar), "column header");

    scroll_by(cx, -2000.);
    assert!(
        cx.debug_bounds("sticky-header").is_none(),
        "back at the top"
    );
}

#[gpui_kit::test]
fn the_sticky_controls_fit_each_layout_class(cx: &mut TestAppContext) {
    let cx = open_long_mix(cx);
    let cases = [
        (
            (1400., 900.),
            ["mix-bar-shuffle", "mix-bar-Add", "mix-bar-Share"],
        ),
        ((1000., 800.), ["mix-bar-shuffle", "", ""]),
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
        assert!(is_inside(cx, "mix-bar-play", bar), "{width}: play");
        assert!(is_inside(cx, "mix-bar-More", bar), "{width}: more");
        let shown = ["mix-bar-shuffle", "mix-bar-Add", "mix-bar-Share"].map(|selector| {
            match cx.debug_bounds(selector) {
                Some(bounds) if bar.contains(&bounds.origin) => selector,
                _ => "",
            }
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
