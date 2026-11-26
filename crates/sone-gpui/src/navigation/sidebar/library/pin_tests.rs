use gpui_kit::{point, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use serde_json::json;

use super::super::tests::{open_sidebar, store_playlists};
use crate::collection::Library;

fn pin(cx: &mut VisualTestContext, key: &'static str) {
    cx.update(|_, cx| Library::global(cx).update(cx, |library, cx| library.toggle_pin(key, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn top_of(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
    f32::from(cx.debug_bounds(selector).expect(selector).origin.y)
}

#[gpui_kit::test]
fn pinned_items_lead_the_list_in_pin_order_and_are_remembered(cx: &mut TestAppContext) {
    let titles = ["a", "b", "c", "d"].map(String::from);
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &titles));

    pin(cx, "playlist-p3");
    pin(cx, "playlist-p1");

    assert!(top_of(cx, "sidebar-loved-tracks") < top_of(cx, "sidebar-playlist-p1"));
    assert!(top_of(cx, "sidebar-playlist-p1") < top_of(cx, "sidebar-playlist-p3"));
    assert!(top_of(cx, "sidebar-playlist-p3") < top_of(cx, "sidebar-playlist-p0"));
    let stored_preference = cx.update(|_, cx| {
        let collection = Library::global(cx).read(cx).collection().clone();
        collection.store().preference("sidebar-pins").unwrap()
    });
    assert_eq!(
        stored_preference,
        Some(json!(["playlist-p1", "playlist-p3"]))
    );

    pin(cx, "playlist-p1");
    assert!(top_of(cx, "sidebar-playlist-p3") < top_of(cx, "sidebar-playlist-p1"));
}

#[gpui_kit::test]
fn dragging_a_pinned_row_onto_another_reorders_the_pins(cx: &mut TestAppContext) {
    let titles = ["a", "b", "c"].map(String::from);
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &titles));
    pin(cx, "playlist-p0");
    pin(cx, "playlist-p1");
    let first = cx.debug_bounds("sidebar-playlist-p1").unwrap().center();
    let second = cx.debug_bounds("sidebar-playlist-p0").unwrap().center();

    cx.simulate_mouse_down(first, MouseButton::Left, Modifiers::default());
    for step in 1..=4 {
        let position = point(first.x, first.y + (second.y - first.y) * (step as f32 / 4.));
        cx.simulate_mouse_move(position, Some(MouseButton::Left), Modifiers::default());
    }
    cx.simulate_mouse_up(second, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(top_of(cx, "sidebar-playlist-p0") < top_of(cx, "sidebar-playlist-p1"));
}

#[gpui_kit::test]
fn only_top_level_items_of_the_library_can_be_pinned(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &["a".into()]));

    let can_pin = |cx: &mut VisualTestContext, key: &str| {
        cx.update(|_, cx| Library::global(cx).read(cx).can_pin(key))
    };

    assert!(can_pin(cx, "playlist-p0"));
    assert!(!can_pin(cx, "playlist-elsewhere"));
    assert!(!can_pin(cx, "album-7"));
    assert!(!can_pin(cx, "loved-tracks"));
}

#[gpui_kit::test]
fn stored_pins_do_not_overwrite_a_pin_made_before_they_arrived(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| {
        store_playlists(store, &["a".into(), "b".into()]);
        store
            .set_preference("sidebar-pins", &json!(["playlist-p0"]))
            .unwrap();
    });
    cx.update(|_, cx| {
        Library::global(cx).update(cx, |library, cx| {
            library.toggle_pin("playlist-p1", cx);
            library.restore(cx);
        })
    });
    cx.run_until_parked();

    let pinned = cx.update(|_, cx| Library::global(cx).read(cx).pinned_keys().to_vec());

    assert_eq!(pinned, ["playlist-p1", "playlist-p0"]);
}
