use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{point, px, size, TestAppContext, VisualTestContext};
use sone_core::ErrorKind;
use sone_sync::{SyncMode, SyncScope};
use tidal_client::tidal_api::FavoriteKind;

use super::{
    apply_window_size, click, list_ids, mark_synced, open_view, redraw, settle, store_favorites,
    store_tracks,
};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, open_library, wait_until};
use crate::collection::Library;
use crate::library::favorites_view::loved_tracks::build_loved_source;
use crate::library::track_sort::SortColumn;

#[gpui_kit::test]
fn the_video_grid_follows_the_window_width(cx: &mut TestAppContext) {
    open_library(cx, |store| {
        let rows: Vec<(u64, &str, &str)> = (1..=6).map(|id| (id, "Clip", "2026")).collect();
        store_favorites(store, FavoriteKind::Video, &rows);
    });
    mark_synced(cx);
    let (_, cx) = open_view(cx);
    click(cx, "favorites-Videos");

    cx.simulate_resize(size(px(500.), px(2000.)));
    cx.run_until_parked();

    let last_card = cx.debug_bounds("video-card-6");
    redraw(cx);
    assert_eq!(cx.debug_bounds("video-card-6"), last_card);
}

#[gpui_kit::test]
fn a_sort_chosen_before_the_stored_one_is_read_stays(cx: &mut TestAppContext) {
    open_library(cx, store_tracks);
    mark_synced(cx);
    let (view, window_cx) = open_view(cx);
    click(window_cx, "sort-Length");
    window_cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.restore_sort(cx);
            view.sort_by(SortColumn::Name, cx);
        })
    });
    window_cx.run_until_parked();

    assert_eq!(list_ids(&view, window_cx), [2, 1, 3]);
}

#[gpui_kit::test]
fn sorting_loved_tracks_reorders_the_queue_and_the_order_header_restores_it(
    cx: &mut TestAppContext,
) {
    open_library(cx, store_tracks);
    mark_synced(cx);
    let (view, cx) = open_view(cx);
    let (player, tracks) = view.read_with(cx, |view, _| {
        (view.player.clone(), view.tracks.tracks.clone())
    });
    player.update(cx, |player, cx| {
        player.play_queue(tracks, 0, build_loved_source(), cx)
    });
    let upcoming_ids = |cx: &mut VisualTestContext| -> Vec<u64> {
        player.read_with(cx, |player, _| {
            let upcoming_entries = player.context_queue().iter();
            upcoming_entries.map(|entry| entry.track.id).collect()
        })
    };
    assert_eq!(upcoming_ids(cx), [3, 1]);

    click(cx, "sort-Name");
    assert_eq!(upcoming_ids(cx), [1, 3]);

    click(cx, "sort-Order");
    assert_eq!(list_ids(&view, cx), [2, 3, 1]);
    assert_eq!(upcoming_ids(cx), [3, 1]);
}

#[gpui_kit::test]
fn the_sort_menu_sorts_loved_tracks_on_mobile(cx: &mut TestAppContext) {
    open_library(cx, store_tracks);
    mark_synced(cx);
    let (view, cx) = open_view(cx);
    assert!(cx.debug_bounds("track-sort-button").is_none());

    apply_window_size(cx, 500., 900.);
    settle(cx);
    assert!(cx.debug_bounds("sort-Name").is_none());
    click(cx, "track-sort-button");
    click(cx, "sort-option-Name");
    assert_eq!(list_ids(&view, cx), [2, 1, 3]);

    click(cx, "track-sort-button");
    click(cx, "sort-option-Name");
    assert_eq!(list_ids(&view, cx), [3, 1, 2]);

    click(cx, "track-sort-button");
    click(cx, "sort-option-Order");
    assert_eq!(list_ids(&view, cx), [2, 3, 1]);
}

#[gpui_kit::test]
fn the_last_of_several_quick_sort_choices_is_kept(cx: &mut TestAppContext) {
    open_library(cx, store_tracks);
    mark_synced(cx);
    let (view, window_cx) = open_view(cx);
    window_cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            for column in [SortColumn::Artist, SortColumn::Album, SortColumn::Name] {
                view.sort_by(column, cx);
            }
        })
    });
    window_cx.run_until_parked();

    let (view, cx) = open_view(cx);

    view.read_with(cx, |view, _| assert_eq!(view.sort.column, SortColumn::Name));
}

#[gpui_kit::test]
fn the_banner_rests_while_it_is_scrolled_away(cx: &mut TestAppContext) {
    open_library(cx, |store| {
        let rows: Vec<(u64, &str, &str)> = (1..200).map(|id| (id, "Song", "2026")).collect();
        store_favorites(store, FavoriteKind::Track, &rows);
    });
    mark_synced(cx);
    let (view, cx) = open_view(cx);
    let frame_count = Rc::new(Cell::new(0));
    let counter = frame_count.clone();
    let banner = view.read_with(cx, |view, _| view.banner.clone());
    cx.update(|window, cx| {
        window.activate_window();
        cx.observe(&banner, move |_, _| counter.set(counter.get() + 1))
            .detach();
    });
    let advance = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    };
    advance(cx);
    assert!(frame_count.get() > 0);

    view.read_with(cx, |view, _| {
        view.scroll_handle.set_offset(point(px(0.), px(-2000.)))
    });
    settle(cx);
    frame_count.set(0);
    advance(cx);

    assert_eq!(frame_count.get(), 0);
}

#[gpui_kit::test]
fn a_failed_first_sync_is_not_an_empty_collection(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    for _ in 0..4 {
        let fault = fake_tidal::Fault::Status(500, "{}".into());
        server.fail_next("GET", "favorites/ids", fault);
    }
    let (view, cx) = open_view(cx);
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        let sync = collection.sync(SyncMode::Delta, SyncScope::Favorites);
        AppState::global(cx).block_on(sync).unwrap_err();
    });

    wait_until(cx, |cx| view.read_with(cx, |view, _| view.tracks.is_parsed));

    cx.update(|_, cx| {
        let library = Library::global(cx);
        let error = library.read(cx).favorites_error(FavoriteKind::Track);
        assert_eq!(error, Some(ErrorKind::Server));
    });
}
