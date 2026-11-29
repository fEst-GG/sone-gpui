use std::sync::OnceLock;
use std::time::Duration;

use gpui_kit::{
    point, px, Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
};
use serde_json::json;
use sone_store::Favorite;
use tidal_client::tidal_api::FavoriteKind;

use super::super::tests::{open_sidebar, store_playlists};
use crate::collection::test_support::sync_library;

const PLAYLIST_COUNT: usize = 4000;
const RENDERED_LIMIT: usize = 150;

fn titles() -> Vec<String> {
    (0..PLAYLIST_COUNT)
        .map(|index| format!("Playlist {index}"))
        .collect()
}

fn selectors() -> &'static [&'static str] {
    static SELECTORS: OnceLock<Vec<&'static str>> = OnceLock::new();
    SELECTORS.get_or_init(|| {
        (0..PLAYLIST_COUNT)
            .map(|index| &*Box::leak(format!("sidebar-playlist-p{index}").into_boxed_str()))
            .collect()
    })
}

fn rendered_count(cx: &mut VisualTestContext, selectors: &[&'static str]) -> usize {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    selectors
        .iter()
        .filter(|selector| cx.debug_bounds(selector).is_some())
        .count()
}

fn build_count(
    sidebar: &gpui_kit::Entity<super::super::Sidebar>,
    cx: &mut VisualTestContext,
) -> usize {
    sidebar.read_with(cx, |sidebar, cx| {
        sidebar.panel().read(cx).listing_build_count()
    })
}

fn open_large_library<'a>(
    cx: &'a mut TestAppContext,
    view: &'static str,
) -> (
    gpui_kit::Entity<super::super::Sidebar>,
    &'a mut VisualTestContext,
) {
    let titles = titles();
    open_sidebar(cx, |store| {
        store_playlists(store, &titles);
        store.set_preference("sidebar-view", &json!(view)).unwrap();
    })
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn scroll_by(cx: &mut VisualTestContext, delta: f32) {
    cx.simulate_event(ScrollEvent {
        position: point(px(140.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn a_large_library_builds_only_the_visible_rows_in_every_view(cx: &mut TestAppContext) {
    let selectors = selectors();
    for view in ["list", "compact-list", "grid", "compact-grid"] {
        let (_, view_cx) = open_large_library(cx, view);
        view_cx.run_until_parked();
        let count = rendered_count(view_cx, selectors);
        assert!(
            (1..RENDERED_LIMIT).contains(&count),
            "{view}: {count} rows built"
        );
    }
}

#[gpui_kit::test]
fn a_collapsed_rail_builds_only_the_visible_rows(cx: &mut TestAppContext) {
    let selectors = selectors();
    let (_, cx) = open_large_library(cx, "list");
    click(cx, "library-collapse");
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();

    let count = rendered_count(cx, selectors);

    assert!((1..RENDERED_LIMIT).contains(&count), "{count} rows built");
}

#[gpui_kit::test]
fn the_list_is_collected_once_while_the_width_glides(cx: &mut TestAppContext) {
    let selectors = selectors();
    let (sidebar, cx) = open_large_library(cx, "grid");
    cx.run_until_parked();
    let builds = build_count(&sidebar, cx);
    assert!(builds >= 1);

    click(cx, "library-collapse");
    for _ in 0..24 {
        cx.executor().advance_clock(Duration::from_millis(16));
        let count = rendered_count(cx, selectors);
        assert!(count < RENDERED_LIMIT, "{count} rows built mid-glide");
    }
    let edge = cx.debug_bounds("sidebar-edge");
    let y = cx.debug_bounds("library-list").unwrap().top() + px(40.);
    if let Some(edge) = edge {
        cx.simulate_mouse_move(point(edge.left() + px(4.), y), None, Modifiers::default());
        cx.simulate_mouse_down(
            point(edge.left() + px(4.), y),
            MouseButton::Left,
            Modifiers::default(),
        );
        for step in 1..=8 {
            let position = point(edge.left() + px(12. * step as f32), y + px(step as f32));
            cx.simulate_mouse_move(position, Some(MouseButton::Left), Modifiers::default());
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        cx.simulate_mouse_up(
            point(edge.left() + px(100.), y),
            MouseButton::Left,
            Modifiers::default(),
        );
    }
    cx.run_until_parked();

    assert_eq!(build_count(&sidebar, cx), builds);
}

#[gpui_kit::test]
fn the_list_is_collected_again_when_the_data_or_the_filter_changes(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_large_library(cx, "list");
    cx.run_until_parked();
    let initial = build_count(&sidebar, cx);

    click(cx, "library-chip-playlists");
    assert_eq!(build_count(&sidebar, cx), initial + 1);

    click(cx, "library-chip-clear");
    assert_eq!(build_count(&sidebar, cx), initial + 2);

    click(cx, "library-sort");
    click(cx, "sort-option-Alphabetical");
    assert_eq!(build_count(&sidebar, cx), initial + 3);

    sync_library(cx, |store| store_playlists(store, &["only".into()]));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(build_count(&sidebar, cx) > initial + 3);
    assert!(cx.debug_bounds("sidebar-playlist-p0").is_some());
    assert!(cx.debug_bounds("sidebar-playlist-p1").is_none());
}

#[gpui_kit::test]
fn rows_sit_at_the_declared_pitch_in_every_view(cx: &mut TestAppContext) {
    for view in ["list", "compact-list", "grid", "compact-grid"] {
        let (_, view_cx) = open_large_library(cx, view);
        view_cx.run_until_parked();
        view_cx.update(|window, cx| window.draw(cx).clear(cx));
        let first = view_cx.debug_bounds("sidebar-loved-tracks").unwrap();
        let below = selectors()
            .iter()
            .filter_map(|selector| view_cx.debug_bounds(selector))
            .find(|bounds| bounds.top() > first.top())
            .expect(view);

        let width = f32::from(first.size.width);
        let (pitch, height) = match view {
            "list" => (57., 56.),
            "compact-list" => (33., 32.),
            "grid" => (width + 37., width + 37.),
            _ => (width, width),
        };
        assert_eq!(f32::from(below.top() - first.top()), pitch, "{view}");
        assert_eq!(f32::from(first.size.height), height, "{view}");
    }
}

#[gpui_kit::test]
fn every_kind_of_entry_has_the_declared_height(cx: &mut TestAppContext) {
    let selectors = [
        "sidebar-loved-tracks",
        "sidebar-playlist-p0",
        "sidebar-album-7",
        "sidebar-artist-7",
        "sidebar-mix-7",
    ];
    for view in ["list", "compact-list", "grid", "compact-grid"] {
        let (_, view_cx) = open_sidebar(cx, |store| {
            store_playlists(store, &["A".into()]);
            for (kind, item) in [
                (FavoriteKind::Album, json!({ "title": "Album" })),
                (FavoriteKind::Artist, json!({ "name": "Artist" })),
                (
                    FavoriteKind::Mix,
                    json!({ "title": "Mix", "subTitle": "Daily" }),
                ),
            ] {
                let favorite = Favorite {
                    id: "7".into(),
                    added_at: "2026".into(),
                    item,
                };
                store.upsert_favorites(kind, &[favorite]).unwrap();
            }
            store.set_preference("sidebar-view", &json!(view)).unwrap();
        });
        view_cx.run_until_parked();
        view_cx.update(|window, cx| window.draw(cx).clear(cx));

        let heights: Vec<f32> = selectors
            .iter()
            .map(|selector| f32::from(view_cx.debug_bounds(selector).expect(selector).size.height))
            .collect();

        assert!(
            heights.iter().all(|height| *height == heights[0]),
            "{view}: {heights:?}"
        );
    }
}

#[gpui_kit::test]
fn a_filter_that_shortens_the_list_scrolls_back_to_the_rows(cx: &mut TestAppContext) {
    let (_, cx) = open_large_library(cx, "list");
    cx.run_until_parked();
    scroll_by(cx, -100_000.);
    assert!(cx.debug_bounds("sidebar-playlist-p0").is_none());

    sync_library(cx, |store| {
        store_playlists(store, &["a".into(), "b".into()])
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("sidebar-playlist-p1").is_some());
}

#[gpui_kit::test]
fn scrolling_reaches_the_end_and_the_position_survives_a_redraw(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_large_library(cx, "list");
    cx.run_until_parked();

    scroll_by(cx, -2000.);
    let selectors = selectors();
    let rendered: Vec<_> = selectors
        .iter()
        .filter(|selector| cx.debug_bounds(selector).is_some())
        .collect();
    assert!(!rendered.is_empty());
    assert!(cx.debug_bounds("sidebar-loved-tracks").is_none());
    let probe = **rendered.first().unwrap();
    let before = cx.debug_bounds(probe).unwrap().top();

    sidebar.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert_eq!(cx.debug_bounds(probe).unwrap().top(), before);
    for _ in 0..40 {
        scroll_by(cx, -100_000.);
    }
    assert!(cx.debug_bounds("sidebar-playlist-p3999").is_some());
}
