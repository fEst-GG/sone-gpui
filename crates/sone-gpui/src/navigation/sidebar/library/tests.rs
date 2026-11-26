use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;
use sone_store::{Favorite, LibraryStore};
use tidal_client::tidal_api::FavoriteKind;

use super::super::tests::{open_sidebar, store_playlists};
use super::collect::collect_entries;
use crate::collection::test_support::{open_library, sync_library};
use crate::collection::{Library, RecentKind};
use crate::navigation::ViewSelected;

fn store_favorites(store: &LibraryStore) {
    for (kind, item) in [
        (
            FavoriteKind::Album,
            json!({ "title": "Album", "artist": { "name": "Ana" } }),
        ),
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
}

fn measure_top(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    f32::from(cx.debug_bounds(selector).expect(selector).origin.y)
}

#[gpui_kit::test]
fn every_kind_is_listed_together_and_a_row_opens_its_page(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_sidebar(cx, |store| {
        store_playlists(store, &["A".into()]);
        store_favorites(store);
    });
    let views = Rc::new(RefCell::new(Vec::new()));
    let _subscription = cx.update(|_, cx| {
        let views = views.clone();
        cx.subscribe(&sidebar, move |_, ViewSelected(view), _| {
            views.borrow_mut().push(view.title().to_string());
        })
    });

    for selector in [
        "sidebar-loved-tracks",
        "sidebar-playlist-p0",
        "sidebar-album-7",
        "sidebar-artist-7",
        "sidebar-mix-7",
    ] {
        let row = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(row.center(), Modifiers::default());
    }

    assert_eq!(
        *views.borrow(),
        ["Loved Tracks", "A", "Album", "Artist", "Mix"]
    );
}

#[gpui_kit::test]
fn loved_tracks_lead_then_recent_playlists_then_the_newest(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| {
        store_playlists(store, &["a".into(), "b".into(), "c".into()]);
        store_favorites(store);
    });
    cx.update(|_, cx| {
        Library::global(cx).update(cx, |library, cx| {
            library.push_recent(RecentKind::Playlists, "p2", cx);
            library.push_recent(RecentKind::Playlists, "p1", cx);
        })
    });

    let order = [
        "sidebar-loved-tracks",
        "sidebar-playlist-p1",
        "sidebar-playlist-p2",
        "sidebar-playlist-p0",
    ];
    let tops: Vec<f32> = order
        .iter()
        .map(|selector| measure_top(cx, selector))
        .collect();

    assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "{tops:?}");
}

#[gpui_kit::test]
fn a_row_names_its_kind_and_owner(cx: &mut TestAppContext) {
    open_library(cx, |store| {
        store_playlists(store, &["A".into()]);
        store_favorites(store);
    });

    let subtitles: Vec<String> = cx.update(|cx| {
        let library = Library::global(cx);
        let entries = collect_entries(library.read(cx), Some(1));
        entries.into_iter().map(|entry| entry.subtitle).collect()
    });

    assert_eq!(
        subtitles,
        [
            "Playlist",
            "Playlist · You",
            "Album · Ana",
            "Artist",
            "Mix · Daily"
        ]
    );
}

#[gpui_kit::test]
fn a_chip_narrows_the_list_and_the_cross_clears_it(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| {
        store_playlists(store, &["A".into()]);
        store_favorites(store);
    });
    let click = |cx: &mut VisualTestContext, selector: &'static str| {
        let bounds = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(bounds.center(), Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };

    click(cx, "library-chip-albums");
    assert!(cx.debug_bounds("sidebar-album-7").is_some());
    assert!(cx.debug_bounds("sidebar-playlist-p0").is_none());
    assert!(cx.debug_bounds("sidebar-loved-tracks").is_none());
    assert!(cx.debug_bounds("library-chip-playlists").is_none());

    click(cx, "library-chip-clear");
    assert!(cx.debug_bounds("sidebar-playlist-p0").is_some());
    assert!(cx.debug_bounds("library-chip-playlists").is_some());
    assert!(cx.debug_bounds("library-chip-clear").is_none());

    click(cx, "library-chip-playlists");
    assert!(cx.debug_bounds("sidebar-loved-tracks").is_some());
    assert!(cx.debug_bounds("sidebar-album-7").is_none());
    click(cx, "library-chip-playlists");
    assert!(cx.debug_bounds("sidebar-album-7").is_some());
}

#[gpui_kit::test]
fn a_library_without_playlists_offers_to_create_one(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    sync_library(cx, |_| {});
    cx.update(|window, cx| {
        Library::global(cx).update(cx, |library, cx| library.mark_synced(cx));
        window.draw(cx).clear(cx);
    });

    assert!(cx.debug_bounds("create-playlist").is_some());
}

#[gpui_kit::test]
fn a_library_with_playlists_does_not_offer_to_create_one(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &["A".into()]));

    assert!(cx.debug_bounds("create-playlist").is_none());
}
