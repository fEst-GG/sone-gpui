use gpui_kit::{
    point, px, size, Bounds, Pixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
};

use super::{forty_tracks, load_album, open_focused_album};
use crate::window_layout::AdaptiveLayout;

fn scroll_by(cx: &mut VisualTestContext, distance: f32) {
    cx.simulate_event(ScrollEvent {
        position: point(px(600.), px(300.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-distance))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn is_inside(cx: &mut VisualTestContext, selector: &'static str, area: Bounds<Pixels>) -> bool {
    let bounds = cx.debug_bounds(selector).expect(selector);
    area.contains(&bounds.origin) && bounds.bottom() <= area.bottom()
}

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
