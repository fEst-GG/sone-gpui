use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;
use sone_store::{Favorite, LibraryStore, OfflineCollection};
use tidal_client::tidal_api::FavoriteKind;

use super::super::tests::{open_sidebar, show_sidebar, store_playlists, store_playlists_by};
use super::collect::collect_entries;
use crate::collection::test_support::{connect_library, open_library, sync_library, wait_until};
use crate::collection::Library;
use crate::navigation::{AppView, PlaylistSummary, ViewSelected};
use crate::offline::Downloads;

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
            library.push_opened("playlist-p2", cx);
            library.push_opened("playlist-p1", cx);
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
        let downloads = Downloads::global(cx);
        let entries = collect_entries(library.read(cx), downloads.read(cx), Some(1));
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

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn the_playlist_chip_offers_by_you_and_by_others(cx: &mut TestAppContext) {
    let playlists = [("Mine".to_string(), 1), ("Theirs".to_string(), 9)];
    let (sidebar, cx) = open_sidebar(cx, |store| store_playlists_by(store, &playlists));
    let panel = sidebar.read_with(cx, |sidebar, _| sidebar.panel().clone());
    panel.update(cx, |panel, cx| panel.set_user_id(1, cx));
    assert!(cx.debug_bounds("library-chip-by you").is_none());

    click(cx, "library-chip-playlists");
    assert!(cx.debug_bounds("library-chip-by you").is_some());
    click(cx, "library-chip-by others");

    assert!(cx.debug_bounds("sidebar-playlist-p1").is_some());
    assert!(cx.debug_bounds("sidebar-playlist-p0").is_none());
    assert!(cx.debug_bounds("sidebar-loved-tracks").is_some());
    assert!(cx.debug_bounds("library-chip-by you").is_none());
}

#[gpui_kit::test]
fn the_downloaded_chip_lists_what_is_available_offline(cx: &mut TestAppContext) {
    let _server = connect_library(cx, |store| {
        store_playlists(store, &["A".into()]);
        store_favorites(store);
    });
    let (_, cx) = show_sidebar(cx);
    let downloads = cx.update(|_, cx| Downloads::global(cx));
    downloads.update(cx, |downloads, cx| {
        downloads
            .set_enabled(OfflineCollection::LovedTracks, true, cx)
            .detach()
    });
    wait_until(cx, |cx| {
        downloads.read_with(cx, |downloads, _| {
            downloads.is_enabled(&OfflineCollection::LovedTracks)
        })
    });

    click(cx, "library-chip-downloaded");

    assert!(cx.debug_bounds("sidebar-loved-tracks").is_some());
    assert!(cx.debug_bounds("sidebar-playlist-p0").is_none());
    assert!(cx.debug_bounds("sidebar-album-7").is_none());
    click(cx, "library-chip-albums");
    assert!(cx.debug_bounds("sidebar-loved-tracks").is_none());
    assert!(cx.debug_bounds("create-playlist").is_none());
}

#[gpui_kit::test]
fn the_search_filters_by_title_and_closes_on_escape(cx: &mut TestAppContext) {
    let titles = ["Вечерний джаз", "Rock", "Jazz night"].map(String::from);
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &titles));
    assert!(cx.debug_bounds("library-search-input").is_none());

    click(cx, "library-search");
    cx.simulate_input("ДЖАЗ");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("sidebar-playlist-p0").is_some());
    assert!(cx.debug_bounds("sidebar-playlist-p1").is_none());
    assert!(cx.debug_bounds("sidebar-playlist-p2").is_none());

    click(cx, "library-search-clear");
    assert!(cx.debug_bounds("sidebar-playlist-p1").is_some());
    assert!(cx.debug_bounds("library-search-input").is_some());

    cx.simulate_input("zzz");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("sidebar-playlist-p1").is_none());

    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("library-search-input").is_none());
    assert!(cx.debug_bounds("sidebar-playlist-p1").is_some());
}

#[gpui_kit::test]
fn the_playlists_chip_still_offers_to_create_a_playlist(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    sync_library(cx, |_| {});
    cx.update(|window, cx| {
        Library::global(cx).update(cx, |library, cx| library.mark_synced(cx));
        window.draw(cx).clear(cx);
    });

    click(cx, "library-chip-playlists");

    assert!(cx.debug_bounds("create-playlist").is_some());
}

#[test]
fn every_icon_in_the_sidebar_sets_its_own_color() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/navigation/sidebar");
    let mut colorless_icons = Vec::new();
    let mut directories = vec![directory];
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            if path.file_name().is_some_and(|name| name == "tests.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for (start, _) in source.match_indices("svg()") {
                let rest = &source[start + 5..];
                let mut depth = 0;
                let chain_end = rest
                    .find(|c| match c {
                        '(' => {
                            depth += 1;
                            false
                        }
                        ')' if depth == 0 => true,
                        ')' => {
                            depth -= 1;
                            false
                        }
                        ';' => true,
                        _ => false,
                    })
                    .unwrap_or(rest.len());
                if !rest[..chain_end].contains("text_color") {
                    let line = source[..start].matches('\n').count() + 1;
                    colorless_icons.push(format!("{}:{line}", path.display()));
                }
            }
        }
    }
    assert!(
        colorless_icons.is_empty(),
        "icons drawn without a color: {colorless_icons:?}"
    );
}

#[gpui_kit::test]
fn the_empty_search_names_the_query_as_typed(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_sidebar(cx, |store| store_playlists(store, &["a".into()]));
    click(cx, "library-search");
    cx.simulate_input("Zebra");

    let message = sidebar.read_with(cx, |sidebar, cx| {
        sidebar.panel().read(cx).describe_no_results().to_string()
    });

    assert_eq!(message, "No results for \"Zebra\"");
}

#[gpui_kit::test]
fn a_collapsed_rail_shows_that_the_list_is_filtered(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &["a".into()]));
    assert!(cx.debug_bounds("library-filter-dot").is_none());
    click(cx, "library-chip-albums");

    click(cx, "library-collapse");
    assert!(cx.debug_bounds("library-filter-dot").is_some());

    click(cx, "library-collapse");
    assert!(cx.debug_bounds("library-filter-dot").is_none());
    click(cx, "library-chip-clear");
    click(cx, "library-collapse");
    assert!(cx.debug_bounds("library-filter-dot").is_none());
}

#[gpui_kit::test]
fn opening_an_item_moves_it_to_the_top_of_the_recents(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_sidebar(cx, |store| {
        store_playlists(store, &["a".into(), "b".into()]);
        let albums: Vec<Favorite> = ["7", "8"]
            .map(|id| Favorite {
                id: id.into(),
                added_at: format!("2026-{id}"),
                item: json!({ "title": format!("Album {id}"), "artist": { "name": "Ana" } }),
            })
            .into();
        store
            .upsert_favorites(FavoriteKind::Album, &albums)
            .unwrap();
    });
    let open = |cx: &mut VisualTestContext, view: AppView| {
        sidebar.update(cx, |sidebar, cx| sidebar.set_current_view(view, cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };

    open(
        cx,
        AppView::Album {
            album_id: 7,
            title: "Album 7".into(),
        },
    );
    assert!(measure_top(cx, "sidebar-album-7") < measure_top(cx, "sidebar-album-8"));
    open(
        cx,
        AppView::Album {
            album_id: 8,
            title: "Album 8".into(),
        },
    );
    assert!(measure_top(cx, "sidebar-album-8") < measure_top(cx, "sidebar-album-7"));
    open(
        cx,
        AppView::Playlist {
            playlist: PlaylistSummary {
                uuid: "p1".into(),
                ..Default::default()
            },
            is_user_playlist: true,
        },
    );
    assert!(measure_top(cx, "sidebar-playlist-p1") < measure_top(cx, "sidebar-album-8"));
    let stored_preference = cx.update(|_, cx| {
        let collection = Library::global(cx).read(cx).collection().clone();
        collection.store().preference("sidebar-opened").unwrap()
    });
    assert_eq!(
        stored_preference,
        Some(json!(["playlist-p1", "album-8", "album-7"]))
    );
}

#[gpui_kit::test]
fn stored_opened_items_stay_below_one_opened_before_they_arrived(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| {
        store
            .set_preference("sidebar-opened", &json!(["album-1", "album-2"]))
            .unwrap();
    });
    cx.update(|_, cx| {
        Library::global(cx).update(cx, |library, cx| {
            library.push_opened("album-3", cx);
            library.restore(cx);
        })
    });
    cx.run_until_parked();

    let opened = cx.update(|_, cx| Library::global(cx).read(cx).opened_keys().to_vec());

    assert_eq!(opened, ["album-3", "album-1", "album-2"]);
}
