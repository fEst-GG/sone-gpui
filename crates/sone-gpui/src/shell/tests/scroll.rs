use std::cell::Cell;
use std::rc::Rc;

use fake_tidal::{FakeTidal, HeldReply};
use gpui_kit::{
    point, px, Entity, InputEvent, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
};
use serde_json::json;
use sone_store::Favorite;
use tidal_client::tidal_api::FavoriteKind;

use super::{
    build_layout, click, draw_frames, first_view, make_second_view, tall_view, visit, Layout,
};
use crate::collection::test_support::{connect_library, open_library, wait_until};
use crate::collection::Library;
use crate::navigation::{AppView, LibraryFilter, PlaylistSummary};

pub(super) const TRACK_COUNT: u64 = 150;
pub(super) const SCROLL_DISTANCE: f32 = 5000.;
const ALL_ROWS_DISTANCE: f32 = 8000.;

pub(super) fn store_loved_tracks(store: &sone_store::LibraryStore) {
    let favorites: Vec<Favorite> = (1..=TRACK_COUNT)
        .map(|id| Favorite {
            id: id.to_string(),
            added_at: "2026-01-01".into(),
            item: json!({
                "id": id,
                "title": "Song",
                "duration": 180,
                "artist": { "id": 1, "name": "Artist" },
            }),
        })
        .collect();
    store
        .upsert_favorites(FavoriteKind::Track, &favorites)
        .unwrap();
}

pub(super) fn serve_playlist(cx: &mut TestAppContext) -> (FakeTidal, AppView) {
    let server = connect_library(cx, |_| {});
    let items: Vec<u64> = (1..=TRACK_COUNT).collect();
    server.state().add_playlist("p", "Road", &items);
    let view = AppView::Playlist {
        playlist: PlaylistSummary {
            uuid: "p".into(),
            title: "Road".into(),
            ..Default::default()
        },
        is_user_playlist: false,
    };
    (server, view)
}

pub(super) fn serve_album(cx: &mut TestAppContext) -> (FakeTidal, AppView) {
    let server = connect_library(cx, |_| {});
    let tracks: Vec<_> = (1..=TRACK_COUNT)
        .map(|id| json!({ "id": id, "title": "Song", "duration": 180 }))
        .collect();
    let page = json!({ "rows": [{ "modules": [
        { "type": "ALBUM_HEADER", "album": { "id": 5, "title": "Discovery" } },
        { "type": "ALBUM_ITEMS", "pagedList": {
            "totalNumberOfItems": TRACK_COUNT,
            "items": tracks.iter().map(|track| json!({ "item": track })).collect::<Vec<_>>(),
        } },
    ] }] });
    server.state().pages.insert("/v1/pages/album".into(), page);
    let view = AppView::Album {
        album_id: 5,
        title: "Discovery".into(),
    };
    (server, view)
}

pub(super) fn serve_mix(cx: &mut TestAppContext) -> (FakeTidal, AppView) {
    let server = connect_library(cx, |_| {});
    let tracks: Vec<_> = (1..=TRACK_COUNT)
        .map(|id| json!({ "id": id, "title": "Song", "duration": 180 }))
        .collect();
    let page = json!({ "rows": [{ "modules": [
        { "type": "MIX_HEADER", "mix": { "title": "Daily Mix" } },
        { "type": "TRACK_LIST", "pagedList": { "items": tracks } },
    ] }] });
    server.state().pages.insert("/v1/pages/mix".into(), page);
    let view = AppView::Mix {
        mix_id: "mix-1".into(),
        info: None,
    };
    (server, view)
}

fn serve_library_albums(cx: &mut TestAppContext) -> (FakeTidal, AppView) {
    let server = connect_library(cx, |_| {});
    for id in 1..=TRACK_COUNT {
        server.state().like("albums", id);
    }
    (server, AppView::LibraryViewAll(LibraryFilter::Albums))
}

pub(super) fn read_offset(layout: &Entity<Layout>, cx: &VisualTestContext) -> f32 {
    layout.read_with(cx, |layout, cx| {
        -f32::from(layout.current_scroll_handle(cx).offset().y)
    })
}

pub(super) fn read_max_offset(layout: &Entity<Layout>, cx: &VisualTestContext) -> f32 {
    layout.read_with(cx, |layout, cx| {
        f32::from(layout.current_scroll_handle(cx).max_offset().y)
    })
}

pub(super) fn scroll(cx: &mut VisualTestContext, distance: f32) {
    cx.simulate_event(ScrollEvent {
        position: point(px(700.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-distance))),
        ..Default::default()
    });
    draw_frames(cx);
}

pub(super) fn wait_for_rows(layout: &Entity<Layout>, cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        draw_frames(cx);
        read_max_offset(layout, cx) > SCROLL_DISTANCE
    });
}

fn check_restored_offset(view: AppView, cx: &mut TestAppContext) {
    let (layout, cx) = build_layout(cx);
    visit(&layout, cx, &[view]);
    wait_for_rows(&layout, cx);
    scroll(cx, SCROLL_DISTANCE);
    assert_eq!(read_offset(&layout, cx), SCROLL_DISTANCE);

    visit(&layout, cx, &[make_second_view()]);
    draw_frames(cx);
    assert_eq!(read_offset(&layout, cx), 0.);
    click(cx, "header-back");
    wait_for_rows(&layout, cx);
    draw_frames(cx);

    assert_eq!(read_offset(&layout, cx), SCROLL_DISTANCE);
    assert!(cx.debug_bounds("sticky-header").is_some());
}

#[gpui_kit::test]
fn going_back_to_the_loved_tracks_restores_their_scroll_position(cx: &mut TestAppContext) {
    open_library(cx, store_loved_tracks);
    cx.update(|cx| Library::global(cx).update(cx, |library, cx| library.mark_synced(cx)));
    check_restored_offset(AppView::Favorites, cx);
}

#[gpui_kit::test]
fn going_back_to_a_playlist_restores_its_scroll_position(cx: &mut TestAppContext) {
    let (_server, view) = serve_playlist(cx);
    check_restored_offset(view, cx);
}

#[gpui_kit::test]
fn going_back_to_an_album_restores_its_scroll_position(cx: &mut TestAppContext) {
    let (_server, view) = serve_album(cx);
    check_restored_offset(view, cx);
}

#[gpui_kit::test]
fn going_back_to_a_mix_restores_its_scroll_position(cx: &mut TestAppContext) {
    let (_server, view) = serve_mix(cx);
    check_restored_offset(view, cx);
}

#[gpui_kit::test]
fn going_back_to_a_library_page_restores_its_scroll_position(cx: &mut TestAppContext) {
    let (_server, view) = serve_library_albums(cx);
    check_restored_offset(view, cx);
}

#[gpui_kit::test]
fn a_scroll_during_the_restore_keeps_the_new_position(cx: &mut TestAppContext) {
    let (server, view) = serve_playlist(cx);
    let (layout, cx) = build_layout(cx);
    visit(&layout, cx, &[view]);
    wait_until(cx, |cx| {
        draw_frames(cx);
        read_max_offset(&layout, cx) > ALL_ROWS_DISTANCE
    });
    let end = read_max_offset(&layout, cx);
    scroll(cx, end);
    visit(&layout, cx, &[make_second_view()]);
    let first_page = server.hold_next("GET", "/playlists/p/items");
    let second_page = server.hold_next("GET", "/playlists/p/items");
    first_page.release();
    click(cx, "header-back");
    wait_for_rows(&layout, cx);
    scroll(cx, 300.);
    second_page.release();
    wait_until(cx, |cx| {
        draw_frames(cx);
        read_max_offset(&layout, cx) >= end
    });

    assert_eq!(read_offset(&layout, cx), 300.);
}

#[gpui_kit::test]
fn forward_to_a_focused_album_restores_its_scroll_position_instead_of_centering_again(
    cx: &mut TestAppContext,
) {
    let (_server, _) = serve_album(cx);
    let (layout, cx) = build_layout(cx);
    visit(
        &layout,
        cx,
        &[first_view(), AppView::focus_track(5, "Discovery", 100)],
    );
    wait_for_rows(&layout, cx);
    let centered = read_offset(&layout, cx);
    scroll(cx, -2500.);
    let scrolled = read_offset(&layout, cx);
    assert_ne!(scrolled, centered);

    click(cx, "header-back");
    draw_frames(cx);
    click(cx, "header-forward");
    wait_for_rows(&layout, cx);
    draw_frames(cx);

    assert_eq!(read_offset(&layout, cx), scrolled);
}

const RESTORED_DISTANCE: f32 = 2000.;

fn leave_album_from_a_tall_page(
    server: &FakeTidal,
    layout: &Entity<Layout>,
    cx: &mut VisualTestContext,
    album: AppView,
) -> HeldReply {
    visit(layout, cx, &[album]);
    wait_for_rows(layout, cx);
    scroll(cx, RESTORED_DISTANCE);
    visit(layout, cx, &[tall_view()]);
    draw_frames(cx);
    assert!(read_max_offset(layout, cx) > RESTORED_DISTANCE);
    let reply = server.hold_next("GET", "/pages/album");
    click(cx, "header-back");
    draw_frames(cx);
    reply
}

#[gpui_kit::test]
fn going_back_to_an_album_from_a_taller_page_restores_its_scroll_position(cx: &mut TestAppContext) {
    let (server, album) = serve_album(cx);
    let (layout, cx) = build_layout(cx);
    let reply = leave_album_from_a_tall_page(&server, &layout, cx, album);
    reply.release();
    wait_for_rows(&layout, cx);
    draw_frames(cx);

    assert_eq!(read_offset(&layout, cx), RESTORED_DISTANCE);
}

#[gpui_kit::test]
fn a_scroll_after_the_restore_keeps_the_new_position(cx: &mut TestAppContext) {
    let (server, album) = serve_album(cx);
    let (layout, cx) = build_layout(cx);
    let reply = leave_album_from_a_tall_page(&server, &layout, cx, album);
    reply.release();
    wait_for_rows(&layout, cx);
    scroll(cx, -300.);
    for _ in 0..40 {
        draw_frames(cx);
    }

    assert_eq!(read_offset(&layout, cx), RESTORED_DISTANCE - 300.);
}

#[gpui_kit::test]
fn a_wheel_notch_at_the_end_of_a_mix_leaves_the_offset_in_range(cx: &mut TestAppContext) {
    let (_server, view) = serve_mix(cx);
    let (layout, cx) = build_layout(cx);
    visit(&layout, cx, &[view]);
    wait_for_rows(&layout, cx);
    let end = read_max_offset(&layout, cx);
    scroll(cx, end);
    draw_frames(cx);
    let handle = layout.read_with(cx, |layout, cx| layout.current_scroll_handle(cx));

    let notch = ScrollEvent {
        position: point(px(700.), px(400.)),
        delta: ScrollDelta::Lines(point(0., -3.)),
        ..Default::default()
    };
    let offset = Rc::new(Cell::new(0.));
    cx.update(|window, cx| {
        window.dispatch_event(notch.to_platform_input(), cx);
        let (handle, offset) = (handle.clone(), offset.clone());
        cx.defer(move |_| offset.set(-f32::from(handle.offset().y)));
    });

    assert_eq!(offset.get(), end);
}
