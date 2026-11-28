use fake_tidal::{FakeTidal, HeldReply};
use gpui_kit::{px, size, Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use sone_store::Favorite;
use tidal_client::tidal_api::FavoriteKind;

use super::scroll::{
    read_max_offset, read_offset, scroll, serve_album, serve_mix, serve_playlist, wait_for_rows,
    TRACK_COUNT,
};
use super::{build_layout, click, draw_frames, first_view, make_second_view, visit, Layout};
use crate::collection::test_support::{open_library, wait_until};
use crate::collection::Library;
use crate::navigation::AppView;

const FOCUSED_TRACK_ID: u64 = 100;
const MISSING_TRACK_ID: u64 = 9999;
const LATER_PAGE_TRACK_ID: u64 = 130;
const ALL_ROWS_DISTANCE: f32 = 8000.;
const DESKTOP_WIDTH: f32 = 1200.;
const MOBILE_WIDTH: f32 = 500.;
const CENTER_TOLERANCE: f32 = 2.;
const LOVED_LEADING_ITEMS: usize = 3;

fn store_dated_loved_tracks(store: &sone_store::LibraryStore) {
    let favorites: Vec<Favorite> = (1..=TRACK_COUNT)
        .map(|id| Favorite {
            id: id.to_string(),
            added_at: format!("2026-01-01T{:02}:{:02}:00Z", id / 60, id % 60),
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

fn serve_loved_tracks(cx: &mut TestAppContext) {
    open_library(cx, store_dated_loved_tracks);
    cx.update(|cx| Library::global(cx).update(cx, |library, cx| library.mark_synced(cx)));
}

fn row_selector(index: usize) -> &'static str {
    Box::leak(format!("track-row-{index}").into_boxed_str())
}

fn distance_from_center(
    layout: &Entity<Layout>,
    cx: &mut VisualTestContext,
    row_index: usize,
) -> Option<f32> {
    let row = cx.debug_bounds(row_selector(row_index))?;
    let viewport = layout.read_with(cx, |layout, cx| layout.current_scroll_handle(cx).bounds());
    let bar_bottom = cx
        .debug_bounds("sticky-header")
        .map_or(viewport.top(), |bar| bar.bottom());
    let visible_center = (bar_bottom + viewport.bottom()) / 2.;
    Some(f32::from((row.center().y - visible_center).abs()))
}

fn wait_until_centered(layout: &Entity<Layout>, cx: &mut VisualTestContext, row_index: usize) {
    wait_until(cx, |cx| {
        draw_frames(cx);
        distance_from_center(layout, cx, row_index)
            .is_some_and(|distance| distance < CENTER_TOLERANCE)
    });
    draw_frames(cx);
    let distance = distance_from_center(layout, cx, row_index).unwrap();
    assert!(distance < CENTER_TOLERANCE, "row is {distance} from center");
}

struct Source {
    view: AppView,
    row_index: usize,
}

fn playlist_source(cx: &mut TestAppContext) -> (Option<FakeTidal>, Source) {
    let (server, view) = serve_playlist(cx);
    let source = Source {
        view,
        row_index: FOCUSED_TRACK_ID as usize - 1,
    };
    (Some(server), source)
}

fn album_source(cx: &mut TestAppContext) -> (Option<FakeTidal>, Source) {
    let (server, view) = serve_album(cx);
    let source = Source {
        view,
        row_index: FOCUSED_TRACK_ID as usize - 1,
    };
    (Some(server), source)
}

fn mix_source(cx: &mut TestAppContext) -> (Option<FakeTidal>, Source) {
    let (server, view) = serve_mix(cx);
    let source = Source {
        view,
        row_index: FOCUSED_TRACK_ID as usize - 1,
    };
    (Some(server), source)
}

fn loved_source(cx: &mut TestAppContext) -> (Option<FakeTidal>, Source) {
    serve_loved_tracks(cx);
    let source = Source {
        view: AppView::Favorites,
        row_index: LOVED_LEADING_ITEMS + (TRACK_COUNT - FOCUSED_TRACK_ID) as usize,
    };
    (None, source)
}

fn check_source_opens_centered(
    open: fn(&mut TestAppContext) -> (Option<FakeTidal>, Source),
    window_width: f32,
    cx: &mut TestAppContext,
) {
    let (_server, source) = open(cx);
    let (layout, cx) = build_layout(cx);
    cx.simulate_resize(size(px(window_width), px(800.)));
    draw_frames(cx);
    let focused_view = source.view.clone().with_track_focus(FOCUSED_TRACK_ID);
    visit(&layout, cx, &[first_view(), focused_view]);

    wait_until_centered(&layout, cx, source.row_index);
    assert!(read_offset(&layout, cx) > 0.);
    assert!(cx.debug_bounds("sticky-header").is_some());
}

fn check_missing_track_opens_at_top(
    open: fn(&mut TestAppContext) -> (Option<FakeTidal>, Source),
    cx: &mut TestAppContext,
) {
    let (_server, source) = open(cx);
    let (layout, cx) = build_layout(cx);
    let focused_view = source.view.clone().with_track_focus(MISSING_TRACK_ID);
    visit(&layout, cx, &[first_view(), focused_view]);

    wait_for_rows(&layout, cx);
    draw_frames(cx);

    assert_eq!(read_offset(&layout, cx), 0.);
}

fn check_back_and_forward_restore(
    open: fn(&mut TestAppContext) -> (Option<FakeTidal>, Source),
    cx: &mut TestAppContext,
) {
    let (_server, source) = open(cx);
    let (layout, cx) = build_layout(cx);
    let focused_view = source.view.clone().with_track_focus(FOCUSED_TRACK_ID);
    visit(&layout, cx, &[first_view(), focused_view]);
    wait_until_centered(&layout, cx, source.row_index);
    scroll(cx, -1500.);
    let scrolled_offset = read_offset(&layout, cx);

    visit(&layout, cx, &[make_second_view()]);
    draw_frames(cx);
    click(cx, "header-back");
    wait_for_rows(&layout, cx);
    draw_frames(cx);
    assert_eq!(read_offset(&layout, cx), scrolled_offset);

    click(cx, "header-back");
    draw_frames(cx);
    click(cx, "header-forward");
    wait_for_rows(&layout, cx);
    draw_frames(cx);
    assert_eq!(read_offset(&layout, cx), scrolled_offset);
}

fn check_reopening_centers_again(
    open: fn(&mut TestAppContext) -> (Option<FakeTidal>, Source),
    cx: &mut TestAppContext,
) {
    let (_server, source) = open(cx);
    let (layout, cx) = build_layout(cx);
    let focused_view = source.view.clone().with_track_focus(FOCUSED_TRACK_ID);
    visit(&layout, cx, &[first_view(), focused_view.clone()]);
    wait_until_centered(&layout, cx, source.row_index);
    scroll(cx, -1500.);
    assert!(
        distance_from_center(&layout, cx, source.row_index).is_none_or(|distance| distance > 100.)
    );

    visit(&layout, cx, &[focused_view]);

    wait_until_centered(&layout, cx, source.row_index);
    click(cx, "header-back");
    assert_eq!(
        layout.read_with(cx, |layout, _| layout.current_view().clone()),
        first_view()
    );
}

macro_rules! source_tests {
    ($($name:ident: $open:ident,)*) => {$(
        mod $name {
            use super::*;

            #[gpui_kit::test]
            fn clicking_playing_from_opens_the_page_centered_on_the_current_track(
                cx: &mut TestAppContext,
            ) {
                check_source_opens_centered($open, DESKTOP_WIDTH, cx);
            }

            #[gpui_kit::test]
            fn the_current_track_is_centered_below_the_sticky_bar_on_mobile(
                cx: &mut TestAppContext,
            ) {
                check_source_opens_centered($open, MOBILE_WIDTH, cx);
            }

            #[gpui_kit::test]
            fn a_track_missing_from_the_source_opens_the_page_at_the_top(cx: &mut TestAppContext) {
                check_missing_track_opens_at_top($open, cx);
            }

            #[gpui_kit::test]
            fn back_and_forward_restore_the_offset_instead_of_centering_again(
                cx: &mut TestAppContext,
            ) {
                check_back_and_forward_restore($open, cx);
            }

            #[gpui_kit::test]
            fn clicking_again_on_the_open_page_centers_the_track_again(cx: &mut TestAppContext) {
                check_reopening_centers_again($open, cx);
            }
        }
    )*};
}

source_tests! {
    playlist: playlist_source,
    loved_tracks: loved_source,
    album: album_source,
    mix: mix_source,
}

fn open_playlist_with_held_pages(
    cx: &mut TestAppContext,
    track_id: u64,
) -> (FakeTidal, Entity<Layout>, &mut VisualTestContext, HeldReply) {
    let (server, view) = serve_playlist(cx);
    let first_page = server.hold_next("GET", "/playlists/p/items");
    let second_page = server.hold_next("GET", "/playlists/p/items");
    let (layout, cx) = build_layout(cx);
    visit(
        &layout,
        cx,
        &[first_view(), view.with_track_focus(track_id)],
    );
    first_page.release();
    wait_until(cx, |cx| {
        draw_frames(cx);
        read_max_offset(&layout, cx) > 0.
    });
    (server, layout, cx, second_page)
}

#[gpui_kit::test]
fn a_track_on_a_later_playlist_page_is_centered_once_its_page_arrives(cx: &mut TestAppContext) {
    let (_server, layout, cx, second_page) = open_playlist_with_held_pages(cx, LATER_PAGE_TRACK_ID);
    assert_eq!(read_offset(&layout, cx), 0.);

    second_page.release();

    wait_until_centered(&layout, cx, LATER_PAGE_TRACK_ID as usize - 1);
}

#[gpui_kit::test]
fn a_scroll_while_the_playlist_loads_cancels_the_centering(cx: &mut TestAppContext) {
    let (_server, layout, cx, second_page) = open_playlist_with_held_pages(cx, LATER_PAGE_TRACK_ID);
    scroll(cx, 300.);

    second_page.release();
    wait_until(cx, |cx| {
        draw_frames(cx);
        read_max_offset(&layout, cx) > ALL_ROWS_DISTANCE
    });
    draw_frames(cx);

    assert_eq!(read_offset(&layout, cx), 300.);
}

fn check_scroll_during_load_cancels(
    layout: &Entity<Layout>,
    cx: &mut VisualTestContext,
    held_reply: HeldReply,
) {
    scroll(cx, 200.);
    let scrolled_offset = read_offset(layout, cx);
    assert!(scrolled_offset > 0., "the loading page did not scroll");

    held_reply.release();
    wait_for_rows(layout, cx);
    draw_frames(cx);

    assert_eq!(read_offset(layout, cx), scrolled_offset);
}

#[gpui_kit::test]
fn a_scroll_while_the_album_loads_cancels_the_centering(cx: &mut TestAppContext) {
    let (server, view) = serve_album(cx);
    let held_reply = server.hold_next("GET", "/pages/album");
    let (layout, cx) = build_layout(cx);
    visit(
        &layout,
        cx,
        &[first_view(), view.with_track_focus(FOCUSED_TRACK_ID)],
    );

    check_scroll_during_load_cancels(&layout, cx, held_reply);
}

#[gpui_kit::test]
fn a_scroll_while_the_mix_loads_cancels_the_centering(cx: &mut TestAppContext) {
    let (server, view) = serve_mix(cx);
    let held_reply = server.hold_next("GET", "/pages/mix");
    let (layout, cx) = build_layout(cx);
    visit(
        &layout,
        cx,
        &[first_view(), view.with_track_focus(FOCUSED_TRACK_ID)],
    );

    check_scroll_during_load_cancels(&layout, cx, held_reply);
}

#[gpui_kit::test]
fn a_scroll_while_the_loved_tracks_load_cancels_the_centering(cx: &mut TestAppContext) {
    open_library(cx, store_dated_loved_tracks);
    let (layout, cx) = build_layout(cx);
    visit(
        &layout,
        cx,
        &[
            first_view(),
            AppView::Favorites.with_track_focus(FOCUSED_TRACK_ID),
        ],
    );
    draw_frames(cx);
    scroll(cx, 200.);
    let scrolled_offset = read_offset(&layout, cx);
    assert!(scrolled_offset > 0., "the loading page did not scroll");

    cx.update(|_, cx| Library::global(cx).update(cx, |library, cx| library.mark_synced(cx)));
    wait_for_rows(&layout, cx);
    draw_frames(cx);

    assert_eq!(read_offset(&layout, cx), scrolled_offset);
}
