use std::time::Duration;

use fake_tidal::Fault;
use gpui_kit::{AppContext, Entity, ScrollHandle, TestAppContext, VisualTestContext};
use serde_json::json;

use super::LibraryAllView;
use crate::collection::test_support::{connect_library, wait_until};
use crate::navigation::LibraryFilter;
use crate::pages::loading::LoadState;
use crate::pages::test_support::{assert_error_centered, is_shown, open_page, open_player};
use crate::pages::PageScroll;

mod pagination;
mod sticky;

#[gpui_kit::test]
fn a_library_page_loads_behind_a_placeholder_header_filter_and_grid(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        LibraryAllView::new(
            LibraryFilter::Albums,
            None,
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    view.update(cx, |view, cx| {
        view.state = LoadState::Loading;
        cx.notify();
    });

    assert!(is_shown(cx, "skeleton-library-header"));
    assert!(is_shown(cx, "skeleton-library-filter"));
    assert!(is_shown(cx, "skeleton-card-17"));
    assert!(!is_shown(cx, "skeleton-card-18"));
    assert!(!is_shown(cx, "filter-input"));
}

#[gpui_kit::test]
fn a_loaded_library_page_shows_its_sort_control_and_empty_text(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        LibraryAllView::new(
            LibraryFilter::Albums,
            None,
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    view.update(cx, |view, cx| {
        view.apply(0, Ok(json!({ "items": [], "totalNumberOfItems": 0 })), cx)
    });

    assert!(is_shown(cx, "library-sort"));
    assert!(is_shown(cx, "filter-input"));
    assert!(!is_shown(cx, "skeleton-library-header"));
}

fn open_view(
    cx: &mut TestAppContext,
    filter: LibraryFilter,
) -> (Entity<LibraryAllView>, &mut VisualTestContext) {
    let player = open_player(cx);
    let view =
        cx.new(|cx| LibraryAllView::new(filter, None, player, PageScroll(ScrollHandle::new()), cx));
    let cx = open_page(cx, view.clone().into());
    (view, cx)
}

fn album_page(range: std::ops::Range<u64>, total: u64) -> serde_json::Value {
    let items: Vec<_> = range
        .map(|id| json!({ "id": id, "title": format!("Album {id}"), "artist": { "name": "A" } }))
        .collect();
    json!({ "items": items, "totalNumberOfItems": total })
}

#[gpui_kit::test]
fn a_failed_page_is_asked_for_again_and_paging_goes_on(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (view, cx) = open_view(cx, LibraryFilter::Albums);
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| matches!(view.state, LoadState::Ready(())))
    });
    for id in 0..120 {
        server.state().like("albums", id);
    }
    server.clear_requests();
    server.fail_next("GET", "/favorites/albums", Fault::Status(500, "{}".into()));

    view.update(cx, |view, cx| view.apply(0, Ok(album_page(0..50, 120)), cx));
    wait_until(cx, |cx| view.read_with(cx, |view, _| view.retry_count == 1));
    cx.executor().advance_clock(Duration::from_secs(3));

    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| view.items.len() == 120)
    });
    let offsets: Vec<String> = server
        .requests_to("GET", "/favorites/albums")
        .iter()
        .map(|request| request.query("offset").to_string())
        .collect();
    assert_eq!(offsets, ["50", "50", "100"]);
}

#[gpui_kit::test]
fn a_refused_page_is_not_asked_for_again(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (view, cx) = open_view(cx, LibraryFilter::Albums);
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| matches!(view.state, LoadState::Ready(())))
    });
    server.clear_requests();
    server.fail_next("GET", "/favorites/albums", Fault::Status(403, "{}".into()));

    view.update(cx, |view, cx| {
        view.is_complete = false;
        view.apply(0, Ok(album_page(0..50, 120)), cx)
    });
    wait_until(cx, |cx| view.read_with(cx, |view, _| view.is_complete));
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();

    assert_eq!(server.requests_to("GET", "/favorites/albums").len(), 1);
}

#[gpui_kit::test]
fn a_playlist_page_with_a_cursor_and_no_readable_entries_is_followed_by_the_next(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    let (view, cx) = open_view(cx, LibraryFilter::Playlists);
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| matches!(view.state, LoadState::Ready(())))
    });
    server.clear_requests();

    view.update(cx, |view, cx| {
        view.apply(
            0,
            Ok(json!({ "items": [{ "junk": true }, { "junk": 2 }], "cursor": "2" })),
            cx,
        )
    });

    wait_until(cx, |_| {
        !server
            .requests_to("GET", "/my-collection/playlists/folders")
            .is_empty()
    });
    let request = &server.requests_to("GET", "/my-collection/playlists/folders")[0];
    assert_eq!(request.query("cursor"), "2");
    assert_eq!(request.query("offset"), "2");
}

#[gpui_kit::test]
fn the_sort_menu_of_a_library_page_stays_inside_the_window(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        LibraryAllView::new(
            LibraryFilter::Albums,
            None,
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    view.update(cx, |view, cx| {
        view.apply(0, Ok(json!({ "items": [], "totalNumberOfItems": 0 })), cx)
    });
    let button = cx.debug_bounds("library-sort").unwrap();
    cx.simulate_click(button.center(), gpui_kit::Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let window = cx.update(|window, _| window.viewport_size());
    let option = cx.debug_bounds("sort-option-NAME").unwrap();

    assert!(option.left() >= gpui_kit::px(0.) && option.right() <= window.width);
    assert!(option.top() >= button.bottom());
}

fn open_sort_menu(cx: &mut TestAppContext) -> &mut gpui_kit::VisualTestContext {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        LibraryAllView::new(
            LibraryFilter::Albums,
            None,
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    view.update(cx, |view, cx| {
        view.apply(0, Ok(json!({ "items": [], "totalNumberOfItems": 0 })), cx)
    });
    click_sort_button(cx);
    cx
}

fn click_sort_button(cx: &mut gpui_kit::VisualTestContext) {
    let button = cx.debug_bounds("library-sort").unwrap();
    cx.simulate_click(button.center(), gpui_kit::Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn the_sort_button_closes_its_open_menu(cx: &mut TestAppContext) {
    let cx = open_sort_menu(cx);
    assert!(cx.debug_bounds("sort-option-NAME").is_some());
    click_sort_button(cx);
    assert!(cx.debug_bounds("sort-option-NAME").is_none());
}

#[gpui_kit::test]
fn a_click_outside_or_a_choice_closes_the_sort_menu(cx: &mut TestAppContext) {
    let cx = open_sort_menu(cx);
    cx.simulate_click(
        gpui_kit::point(gpui_kit::px(5.), gpui_kit::px(500.)),
        gpui_kit::Modifiers::default(),
    );
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("sort-option-NAME").is_none());

    click_sort_button(cx);
    let option = cx.debug_bounds("sort-option-NAME").unwrap();
    cx.simulate_click(option.center(), gpui_kit::Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("sort-option-NAME").is_none());
}

#[gpui_kit::test]
fn a_failed_library_page_centers_its_error_below_the_header(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let player = open_player(cx);
    let view = cx.new(|cx| {
        LibraryAllView::new(
            LibraryFilter::Albums,
            None,
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    view.update(cx, |view, cx| {
        view.state = LoadState::Failed("offline".to_string().into());
        cx.notify();
    });

    assert_error_centered(cx, "retry");
}
