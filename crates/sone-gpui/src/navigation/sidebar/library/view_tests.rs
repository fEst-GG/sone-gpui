use gpui_kit::{px, size, Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;

use super::super::tests::{open_sidebar, show_sidebar, store_playlists, store_playlists_by};
use crate::collection::test_support::{open_library, sync_library};
use crate::collection::Library;

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn origin_of(cx: &mut VisualTestContext, selector: &'static str) -> (f32, f32) {
    let origin = cx.debug_bounds(selector).expect(selector).origin;
    (f32::from(origin.x), f32::from(origin.y))
}

fn choose(cx: &mut VisualTestContext, option: &'static str) {
    click(cx, "library-sort");
    click(cx, option);
}

#[gpui_kit::test]
fn the_picker_sorts_the_list_and_remembers_the_order(cx: &mut TestAppContext) {
    let titles = ["b-two", "a-one", "c-three"].map(String::from);
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &titles));

    choose(cx, "sort-option-Alphabetical");

    assert!(origin_of(cx, "sidebar-playlist-p1").1 < origin_of(cx, "sidebar-playlist-p0").1);
    assert!(origin_of(cx, "sidebar-playlist-p0").1 < origin_of(cx, "sidebar-playlist-p2").1);
    assert!(origin_of(cx, "sidebar-loved-tracks").1 < origin_of(cx, "sidebar-playlist-p1").1);
    let stored_preference = cx.update(|_, cx| {
        let collection = Library::global(cx).read(cx).collection().clone();
        collection.store().preference("sidebar-sort").unwrap()
    });
    assert_eq!(
        stored_preference,
        Some(json!({ "order": "ALPHABETICAL", "direction": "ASC" }))
    );

    click(cx, "sort-option-Alphabetical");
    assert!(origin_of(cx, "sidebar-playlist-p2").1 < origin_of(cx, "sidebar-playlist-p0").1);
}

#[gpui_kit::test]
fn the_creator_order_groups_playlists_by_their_owner(cx: &mut TestAppContext) {
    let playlists = [
        ("one".to_string(), 1),
        ("two".to_string(), 1),
        ("three".to_string(), 1),
    ];
    let (_, cx) = open_sidebar(cx, |store| store_playlists_by(store, &playlists));

    choose(cx, "sort-option-Creator");

    assert!(origin_of(cx, "sidebar-playlist-p0").1 < origin_of(cx, "sidebar-playlist-p2").1);
    assert!(origin_of(cx, "sidebar-playlist-p2").1 < origin_of(cx, "sidebar-playlist-p1").1);
}

#[gpui_kit::test]
fn the_stored_sort_and_view_come_back(cx: &mut TestAppContext) {
    let titles = ["b-two", "a-one"].map(String::from);
    open_library(cx, |store| {
        store_playlists(store, &titles);
        store
            .set_preference(
                "sidebar-sort",
                &json!({ "order": "ALPHABETICAL", "direction": "ASC" }),
            )
            .unwrap();
        store
            .set_preference("sidebar-view", &json!("compact-grid"))
            .unwrap();
    });
    let (_, cx) = show_sidebar(cx);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(origin_of(cx, "sidebar-playlist-p1").0 < origin_of(cx, "sidebar-playlist-p0").0);
}

#[gpui_kit::test]
fn the_views_lay_the_rows_out_as_a_list_or_a_grid(cx: &mut TestAppContext) {
    let titles = ["a", "b", "c", "d"].map(String::from);
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &titles));
    sync_library(cx, |store| store_playlists(store, &titles));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let height_of = |cx: &mut VisualTestContext| {
        f32::from(cx.debug_bounds("sidebar-playlist-p0").unwrap().size.height)
    };
    let list_height = height_of(cx);

    choose(cx, "view-option-CompactList");
    assert!(height_of(cx) < list_height);
    assert_eq!(
        origin_of(cx, "sidebar-playlist-p0").0,
        origin_of(cx, "sidebar-playlist-p1").0
    );

    choose(cx, "view-option-Grid");
    let (first_x, first_y) = origin_of(cx, "sidebar-loved-tracks");
    let (second_x, second_y) = origin_of(cx, "sidebar-playlist-p0");
    assert!(second_x > first_x && second_y == first_y);
    assert!(origin_of(cx, "sidebar-playlist-p1").1 > first_y);

    choose(cx, "view-option-CompactGrid");
    assert!(
        height_of(cx) < f32::from(cx.debug_bounds("sidebar-playlist-p0").unwrap().size.width) + 1.
    );
    assert!(origin_of(cx, "sidebar-playlist-p2").0 > second_x);
}

#[gpui_kit::test]
fn a_stored_arrangement_does_not_overwrite_a_choice_made_before_it_arrived(
    cx: &mut TestAppContext,
) {
    let titles = ["b-two", "a-one"].map(String::from);
    open_library(cx, |store| {
        store_playlists(store, &titles);
        store
            .set_preference("sidebar-view", &json!("compact-grid"))
            .unwrap();
    });
    let (_, cx) = show_sidebar(cx);
    choose(cx, "view-option-List");
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert_eq!(
        origin_of(cx, "sidebar-playlist-p0").0,
        origin_of(cx, "sidebar-playlist-p1").0
    );
}

fn measure_bounds(
    cx: &mut VisualTestContext,
    selector: &'static str,
) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    cx.debug_bounds(selector).expect(selector)
}

#[gpui_kit::test]
fn the_picker_opens_below_its_button_inside_the_window(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    click(cx, "library-sort");
    let window = cx.update(|window, _| window.viewport_size());
    let menu = measure_bounds(cx, "library-picker-menu");
    let button = measure_bounds(cx, "library-sort");

    assert!(menu.left() >= px(0.) && menu.right() <= window.width);
    assert!(menu.top() >= button.bottom() && menu.bottom() <= window.height);
    assert!(menu.left() >= button.left() - px(1.) || menu.right() == window.width - px(8.));
}

#[gpui_kit::test]
fn the_picker_stays_inside_a_narrow_window(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    cx.simulate_resize(size(px(300.), px(700.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    click(cx, "library-sort");

    let menu = measure_bounds(cx, "library-picker-menu");

    assert!(menu.left() >= px(0.) && menu.right() <= px(300.));
}

#[gpui_kit::test]
fn the_picker_rows_are_compact_menu_rows(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    click(cx, "library-sort");

    for selector in ["sort-option-Alphabetical", "view-option-Grid"] {
        let bounds = measure_bounds(cx, selector);
        assert_eq!(f32::from(bounds.size.height), 30., "{selector}");
    }
}

#[gpui_kit::test]
fn the_picker_button_closes_its_open_menu(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    click(cx, "library-sort");
    assert!(cx.debug_bounds("library-picker-menu").is_some());
    click(cx, "library-sort");
    assert!(cx.debug_bounds("library-picker-menu").is_none());
}

#[gpui_kit::test]
fn a_click_outside_closes_the_picker_and_a_choice_closes_it_too(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    click(cx, "library-sort");
    cx.simulate_click(gpui_kit::point(px(700.), px(500.)), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("library-picker-menu").is_none());

    click(cx, "library-sort");
    click(cx, "view-option-Grid");
    assert!(cx.debug_bounds("library-picker-menu").is_none());
}
