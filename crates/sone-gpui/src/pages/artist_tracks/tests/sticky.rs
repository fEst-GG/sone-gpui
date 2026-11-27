use gpui_kit::{px, size, AppContext, ScrollHandle, TestAppContext, VisualTestContext};
use serde_json::json;

use super::super::ArtistTracksView;
use crate::collection::test_support::wait_until;
use crate::pages::loading::LoadState;
use crate::pages::test_support::{
    is_inside, open_player, open_scrolling_page, scroll_page_by as scroll_by,
};
use crate::pages::PageScroll;
use crate::window_layout::AdaptiveLayout;

fn open_long_list(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let player = open_player(cx);
    let handle = ScrollHandle::new();
    let view = cx.new(|cx| {
        ArtistTracksView::new(
            5,
            "Daft Punk".into(),
            player,
            PageScroll(handle.clone()),
            cx,
        )
    });
    let cx = open_scrolling_page(cx, view.clone().into(), handle);
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    let items: Vec<_> = (1..=40)
        .map(|id| json!({ "id": id, "title": format!("Song {id}"), "duration": 60 }))
        .collect();
    view.update(cx, |view, cx| {
        view.apply(0, Ok(json!({ "items": items })), cx)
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
fn the_sticky_header_shows_once_the_play_buttons_scroll_away(cx: &mut TestAppContext) {
    let cx = open_long_list(cx);
    assert!(cx.debug_bounds("sticky-header").is_none(), "at the top");

    scroll_by(cx, 50.);
    assert!(
        cx.debug_bounds("sticky-header").is_none(),
        "controls in view"
    );

    scroll_by(cx, 400.);
    let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
    assert!(is_inside(cx, "artist-tracks-bar-play", bar), "play");
    assert!(is_inside(cx, "artist-tracks-bar-shuffle", bar), "shuffle");
    assert!(is_inside(cx, "track-header", bar), "column header");

    scroll_by(cx, -2000.);
    assert!(
        cx.debug_bounds("sticky-header").is_none(),
        "back at the top"
    );
}

#[gpui_kit::test]
fn the_sticky_controls_fit_each_layout_class(cx: &mut TestAppContext) {
    let cx = open_long_list(cx);
    let cases = [
        ((1400., 900.), true),
        ((1000., 800.), true),
        ((620., 680.), false),
    ];
    for ((width, height), is_desktop) in cases {
        let viewport = size(px(width), px(height));
        cx.update(|_, cx| {
            AdaptiveLayout::global(cx)
                .update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
        });
        cx.simulate_resize(viewport);
        scroll_by(cx, -5000.);
        scroll_by(cx, 600.);

        let bar = cx
            .debug_bounds("sticky-header")
            .unwrap_or_else(|| panic!("{width}: the sticky header"));
        assert!(
            is_inside(cx, "artist-tracks-bar-play", bar),
            "{width}: play"
        );
        let has_in_bar = |selector, cx: &mut VisualTestContext| {
            cx.debug_bounds(selector)
                .is_some_and(|bounds| bar.contains(&bounds.origin))
        };
        assert_eq!(
            has_in_bar("artist-tracks-bar-shuffle", cx),
            is_desktop,
            "{width}: shuffle"
        );
        assert_eq!(
            has_in_bar("track-header", cx),
            is_desktop,
            "{width}: column header"
        );
    }
}
