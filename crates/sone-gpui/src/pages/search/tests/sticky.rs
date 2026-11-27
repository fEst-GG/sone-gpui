use gpui_kit::{px, size, AppContext, ScrollHandle, TestAppContext, VisualTestContext};
use serde_json::json;

use super::super::SearchView;
use crate::collection::test_support::wait_until;
use crate::navigation::SearchTab;
use crate::pages::loading::LoadState;
use crate::pages::test_support::{
    is_inside, open_player, open_scrolling_page, scroll_page_by as scroll_by,
};
use crate::pages::PageScroll;
use crate::window_layout::AdaptiveLayout;

fn open_results(cx: &mut TestAppContext, tab: SearchTab) -> &mut VisualTestContext {
    let player = open_player(cx);
    let handle = ScrollHandle::new();
    let view = cx.new(|cx| {
        SearchView::new(
            "daft".into(),
            Some(tab),
            player,
            PageScroll(handle.clone()),
            cx,
        )
    });
    let cx = open_scrolling_page(cx, view.clone().into(), handle);
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    let tracks: Vec<_> = (1..=40)
        .map(|id| json!({ "id": id, "title": format!("Song {id}"), "duration": 60 }))
        .collect();
    let results = json!({ "tracks": tracks, "albums": [{ "id": 2, "title": "Discovery" }] });
    view.update(cx, |view, cx| view.apply(Ok(results), cx));
    for _ in 0..4 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
    }
    cx
}

#[gpui_kit::test]
fn the_sticky_header_keeps_the_tabs_once_they_scroll_away(cx: &mut TestAppContext) {
    let cx = open_results(cx, SearchTab::Tracks);
    assert!(cx.debug_bounds("sticky-header").is_none(), "at the top");

    scroll_by(cx, 400.);
    let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
    assert!(is_inside(cx, "search-bar-tab-Tracks", bar), "tab");
    assert!(is_inside(cx, "search-bar-tab-Albums", bar), "other tab");
    assert!(is_inside(cx, "track-header", bar), "column header");

    scroll_by(cx, -2000.);
    assert!(
        cx.debug_bounds("sticky-header").is_none(),
        "back at the top"
    );
}

#[gpui_kit::test]
fn only_the_tracks_tab_pins_a_column_header(cx: &mut TestAppContext) {
    let cx = open_results(cx, SearchTab::All);

    scroll_by(cx, 400.);

    let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
    assert!(is_inside(cx, "search-bar-tab-All Results", bar), "tab");
    assert!(!cx
        .debug_bounds("track-header")
        .is_some_and(|header| bar.contains(&header.origin)));
}

#[gpui_kit::test]
fn the_mobile_sticky_header_has_no_column_header(cx: &mut TestAppContext) {
    let cx = open_results(cx, SearchTab::Tracks);
    let viewport = size(px(620.), px(680.));
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
    });
    cx.simulate_resize(viewport);

    scroll_by(cx, 600.);

    let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
    assert!(is_inside(cx, "search-bar-tab-Tracks", bar), "tab");
    assert_eq!(bar.size.height, px(64.));
}
