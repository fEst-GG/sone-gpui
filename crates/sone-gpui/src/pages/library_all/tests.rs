use gpui_kit::{AppContext, TestAppContext};
use serde_json::json;

use super::LibraryAllView;
use crate::navigation::LibraryFilter;
use crate::pages::loading::LoadState;
use crate::pages::test_support::{is_shown, open_page, open_player};

#[gpui_kit::test]
fn a_library_page_loads_behind_a_placeholder_header_filter_and_grid(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let view = cx.new(|cx| LibraryAllView::new(LibraryFilter::Albums, None, player, cx));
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
    let view = cx.new(|cx| LibraryAllView::new(LibraryFilter::Albums, None, player, cx));
    let cx = open_page(cx, view.clone().into());
    view.update(cx, |view, cx| {
        view.apply(0, Ok(json!({ "items": [], "totalNumberOfItems": 0 })), cx)
    });

    assert!(is_shown(cx, "library-sort"));
    assert!(is_shown(cx, "filter-input"));
    assert!(!is_shown(cx, "skeleton-library-header"));
}
