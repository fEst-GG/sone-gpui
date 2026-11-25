use fake_tidal::Fault;
use gpui_kit::{AppContext, ScrollHandle, TestAppContext};
use serde_json::json;

use super::AlbumView;
use crate::collection::test_support::{connect_library, wait_until};
use crate::pages::loading::LoadState;
use crate::pages::test_support::{click, is_shown, open_page, open_player, read_bounds};
use crate::pages::PageScroll;
use crate::toast::{ToastKind, Toaster};

fn open_album(cx: &mut TestAppContext) -> &mut gpui_kit::VisualTestContext {
    open_album_page(
        cx,
        json!({ "album": { "id": 5, "title": "Discovery" }, "tracks": [] }),
    )
}

fn open_album_page(
    cx: &mut TestAppContext,
    page: serde_json::Value,
) -> &mut gpui_kit::VisualTestContext {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        AlbumView::new(
            5,
            "Discovery".into(),
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    view.update(cx, |view, cx| view.apply(Ok(page), cx));
    cx
}

#[gpui_kit::test]
fn adding_an_album_from_its_header_reaches_the_library(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_album(cx);
    assert!(is_shown(cx, "Add"));

    click(cx, "Add");

    wait_until(cx, |_| server.state().is_liked("albums", 5));
    assert!(is_shown(cx, "Added"));
}

#[gpui_kit::test]
fn a_rejected_album_add_is_rolled_back_with_a_toast(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.fail_next("POST", "favorites/albums", Fault::Status(500, "{}".into()));
    let cx = open_album(cx);

    click(cx, "Add");

    let list_toasts = |cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
    };
    wait_until(cx, |cx| !list_toasts(cx).is_empty());
    assert_eq!(
        list_toasts(cx),
        [(ToastKind::Error, "Failed to update library".to_string())]
    );
    wait_until(cx, |cx| is_shown(cx, "Add"));
    assert!(!server.state().is_liked("albums", 5));
}

#[gpui_kit::test]
fn the_more_button_of_an_album_header_opens_its_menu(cx: &mut TestAppContext) {
    let cx = open_album(cx);

    click(cx, "More");

    assert!(is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn an_album_loads_behind_a_control_bar_and_eight_track_rows(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        AlbumView::new(
            5,
            "Discovery".into(),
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

    assert!(is_shown(cx, "skeleton-detail-controls"));
    assert!(is_shown(cx, "skeleton-detail-row-7"));
    assert!(!is_shown(cx, "skeleton-detail-row-8"));
    assert!(!is_shown(cx, "skeleton-detail-filter"));
}

#[gpui_kit::test]
fn the_first_track_row_starts_51_and_a_half_pixels_below_the_column_header(
    cx: &mut TestAppContext,
) {
    let cx = open_album_page(
        cx,
        json!({
            "album": { "id": 5, "title": "Discovery" },
            "tracks": [{ "id": 1, "title": "One", "duration": 60 }],
        }),
    );

    let header = read_bounds(cx, "track-header");
    let row = read_bounds(cx, "track-row-0");

    assert_eq!(f32::from(row.origin.y - header.origin.y), 51.5);
}

#[gpui_kit::test]
fn the_download_toggle_of_an_album_header_enables_its_offline_copy(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let cx = open_album_page(
        cx,
        json!({
            "album": { "id": 5, "title": "Discovery" },
            "tracks": [{ "id": 1, "title": "One", "duration": 60 }],
        }),
    );
    let list_enabled_collections = |cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|_, cx| {
            let collection = crate::backend::AppState::global(cx).collection.clone();
            collection.store().offline_collections().unwrap()
        })
    };
    assert!(is_shown(cx, "playlist-Download"));

    click(cx, "playlist-Download");

    wait_until(cx, |cx| {
        list_enabled_collections(cx) == [sone_store::OfflineCollection::Album(5)]
    });
    assert!(is_shown(cx, "playlist-Downloading") || is_shown(cx, "playlist-Downloaded"));
}
