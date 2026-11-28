use gpui_kit::{TestAppContext, VisualTestContext};

use super::super::tests::{open_sidebar, store_playlists};
use crate::collection::test_support::sync_library;
use crate::collection::Library;

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn top_of(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
    f32::from(cx.debug_bounds(selector).expect(selector).origin.y)
}

fn mark_synced(cx: &mut VisualTestContext) {
    sync_library(cx, |_| {});
    cx.update(|window, cx| {
        Library::global(cx).update(cx, |library, cx| library.mark_synced(cx));
        window.draw(cx).clear(cx);
    });
}

#[gpui_kit::test]
fn loved_tracks_lead_the_skeleton_rows_while_the_library_loads(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});

    assert!(top_of(cx, "sidebar-loved-tracks") < top_of(cx, "sidebar-skeleton-0"));
}

#[gpui_kit::test]
fn loved_tracks_stay_in_an_empty_library(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    mark_synced(cx);

    assert!(cx.debug_bounds("sidebar-loved-tracks").is_some());
    assert!(cx.debug_bounds("create-playlist").is_some());
}

const ORDERS: [&str; 4] = [
    "sort-option-Recents",
    "sort-option-RecentlyAdded",
    "sort-option-Alphabetical",
    "sort-option-Creator",
];
const VIEWS: [&str; 4] = [
    "view-option-List",
    "view-option-CompactList",
    "view-option-Grid",
    "view-option-CompactGrid",
];
const PLAYLISTS: [&str; 3] = [
    "sidebar-playlist-p0",
    "sidebar-playlist-p1",
    "sidebar-playlist-p2",
];

#[gpui_kit::test]
fn loved_tracks_lead_under_every_order_and_view(cx: &mut TestAppContext) {
    let titles = ["b-two", "a-one", "c-three"].map(String::from);
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &titles));

    for order in ORDERS {
        click(cx, "library-sort");
        click(cx, order);
        for (index, view) in VIEWS.into_iter().enumerate() {
            if index > 0 {
                click(cx, "library-sort");
            }
            click(cx, view);
            let loved = cx.debug_bounds("sidebar-loved-tracks").expect(order);
            for playlist in PLAYLISTS {
                let row = cx.debug_bounds(playlist).expect(order);
                assert!(
                    (loved.origin.y, loved.origin.x) < (row.origin.y, row.origin.x),
                    "{order} {view} {playlist}"
                );
            }
        }
    }
}

#[gpui_kit::test]
fn loved_tracks_survive_every_chip_that_includes_playlists(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &["A".into()]));
    click(cx, "library-chip-playlists");

    click(cx, "library-chip-by others");
    assert!(cx.debug_bounds("sidebar-loved-tracks").is_some());
    click(cx, "library-chip-by others");

    click(cx, "library-chip-downloaded");
    assert!(cx.debug_bounds("sidebar-loved-tracks").is_some());
    assert!(cx.debug_bounds("sidebar-playlist-p0").is_none());
}

#[gpui_kit::test]
fn loved_tracks_survive_a_search_that_matches_nothing(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &["A".into()]));
    click(cx, "library-search");
    cx.simulate_input("Zebra");

    assert!(cx.debug_bounds("sidebar-loved-tracks").is_some());
    assert!(cx.debug_bounds("sidebar-playlist-p0").is_none());
}

#[gpui_kit::test]
fn loved_tracks_stay_in_the_rail_of_an_empty_library(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (_, cx) = open_sidebar(cx, |_| {});
    mark_synced(cx);

    click(cx, "library-collapse");

    assert!(cx.debug_bounds("sidebar-loved-tracks").is_some());
}

#[gpui_kit::test]
fn loved_tracks_are_hidden_by_a_chip_without_playlists(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &["A".into()]));

    click(cx, "library-chip-artists");

    assert!(cx.debug_bounds("sidebar-loved-tracks").is_none());
}
