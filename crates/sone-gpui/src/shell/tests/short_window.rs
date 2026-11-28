use gpui_kit::{Modifiers, TestAppContext};
use sone_store::OfflineCollection;
use sone_sync::{SyncMode, SyncScope};

use super::layout_class::{open_playing_layout, resize};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;

#[gpui_kit::test]
fn library_controls_do_not_receive_clicks_over_the_offline_strip_in_a_short_window(
    cx: &mut TestAppContext,
) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, 1240., 380.);
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        collection
            .enable_offline(&OfflineCollection::LovedTracks)
            .unwrap();
        AppState::global(cx).http.block("no route");
    });
    wait_until(cx, |cx| {
        cx.update(|_, cx| {
            let collection = AppState::global(cx).collection.clone();
            let sync = collection.sync(SyncMode::Delta, SyncScope::All);
            AppState::global(cx).block_on(sync).ok();
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds("offline-status").is_some()
    });
    let strip = cx.debug_bounds("offline-status").unwrap();
    let search = cx.debug_bounds("library-search").unwrap();
    let point = search.center();
    assert!(
        strip.contains(&point),
        "the search button must reach into the strip for this check: {search:?} {strip:?}"
    );
    cx.simulate_click(point, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(cx.debug_bounds("library-search"), Some(search));
}

#[gpui_kit::test]
fn the_sort_menu_stays_usable_when_the_library_area_is_squeezed(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, 1240., 380.);
    for selector in ["library-sort", "view-option-Grid"] {
        let bounds = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(bounds.center(), Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert!(cx.debug_bounds("library-picker-menu").is_none());
}
