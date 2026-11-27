use std::time::Duration;

use gpui_kit::{
    px, size, AppContext, Entity, Modifiers, ScrollHandle, TestAppContext, VisualTestContext,
};

use super::super::LibraryAllView;
use super::album_page;
use crate::collection::test_support::wait_until;
use crate::navigation::LibraryFilter;
use crate::pages::loading::LoadState;
use crate::pages::test_support::{
    is_inside, open_player, open_scrolling_page, scroll_page_by as scroll_by,
};
use crate::pages::PageScroll;
use crate::window_layout::AdaptiveLayout;

const PAGE_LEFT: f32 = 16.;
const PAGE_SIDE_PADDING: f32 = 32.;

fn open_long_library(cx: &mut TestAppContext) -> (Entity<LibraryAllView>, &mut VisualTestContext) {
    let player = open_player(cx);
    let handle = ScrollHandle::new();
    let view = cx.new(|cx| {
        LibraryAllView::new(
            LibraryFilter::Albums,
            None,
            player,
            PageScroll(handle.clone()),
            cx,
        )
    });
    let cx = open_scrolling_page(cx, view.clone().into(), handle);
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    view.update(cx, |view, cx| {
        view.apply(0, Ok(album_page(0..120, 120)), cx)
    });
    for _ in 0..4 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
    }
    (view, cx)
}

#[gpui_kit::test]
fn the_sticky_header_shows_once_the_title_scrolls_away(cx: &mut TestAppContext) {
    let (_, cx) = open_long_library(cx);
    for (width, height) in [(1200., 800.), (620., 680.)] {
        let viewport = size(px(width), px(height));
        cx.update(|_, cx| {
            AdaptiveLayout::global(cx)
                .update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
        });
        cx.simulate_resize(viewport);
        scroll_by(cx, -5000.);
        assert!(cx.debug_bounds("sticky-header").is_none(), "{width}: top");

        scroll_by(cx, 20.);
        assert!(cx.debug_bounds("sticky-header").is_none(), "{width}: title");

        scroll_by(cx, 400.);
        let bar = cx
            .debug_bounds("sticky-header")
            .unwrap_or_else(|| panic!("{width}: the sticky header"));
        assert!(is_inside(cx, "filter-input", bar), "{width}: filter");
        assert!(is_inside(cx, "library-sort", bar), "{width}: sort");
        let title_left = cx.debug_bounds("sticky-title").expect("title").origin.x;
        assert_eq!(
            title_left,
            px(PAGE_LEFT + PAGE_SIDE_PADDING),
            "{width}: title"
        );

        scroll_by(cx, -5000.);
        assert!(cx.debug_bounds("sticky-header").is_none(), "{width}: back");
    }
}

#[gpui_kit::test]
fn the_filter_keeps_its_text_and_focus_across_the_sticky_header(cx: &mut TestAppContext) {
    let (view, cx) = open_long_library(cx);
    let bounds = cx.debug_bounds("filter-input").expect("the filter");
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.simulate_input("Al");

    scroll_by(cx, 600.);
    assert!(cx.debug_bounds("sticky-header").is_some());
    cx.simulate_input("bum");
    scroll_by(cx, -600.);
    assert!(cx.debug_bounds("sticky-header").is_none());
    cx.simulate_input(" 1");
    scroll_by(cx, 600.);
    assert!(cx.debug_bounds("sticky-header").is_some());
    cx.simulate_input("1");

    cx.executor().advance_clock(Duration::from_millis(400));
    let text = view.read_with(cx, |view, cx| view.filter_input.read(cx).text(cx));
    assert_eq!(text, "Album 11");
}
