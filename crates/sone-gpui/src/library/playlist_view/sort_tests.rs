use gpui_kit::base::Root;
use gpui_kit::{AppContext, Entity, Modifiers, TestAppContext, VisualTestContext};

use super::tests::{list_track_ids, make_tracks, open_server_playlist, redraw, Harness};
use super::PlaylistView;
use crate::collection::test_support::{connect_library, wait_until};
use crate::collection::{Library, PlaylistItemRemoved};
use crate::library::track_sort::{SortColumn, TrackSort};
use crate::navigation::PlaylistSummary;
use crate::playback::Player;
use crate::window_layout::AdaptiveLayout;

fn click_sort(cx: &mut VisualTestContext, selector: &'static str) {
    let label = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(label.center(), Modifiers::default());
    redraw(cx);
}

fn list_server_indices(view: &Entity<PlaylistView>, cx: &mut VisualTestContext) -> Vec<u32> {
    view.read_with(cx, |view, _| view.server_indices.clone())
}

#[gpui_kit::test]
fn a_column_click_sorts_the_playlist_and_a_second_one_flips_it(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10, 9, 100]);
    let (view, cx) = open_server_playlist(cx, &server, true);
    assert_eq!(list_track_ids(&view, cx), [10, 9, 100]);

    click_sort(cx, "sort-Name");
    assert_eq!(list_track_ids(&view, cx), [10, 100, 9]);
    assert_eq!(list_server_indices(&view, cx), [0, 2, 1]);

    click_sort(cx, "sort-Name");
    assert_eq!(list_track_ids(&view, cx), [9, 100, 10]);
}

fn upcoming_ids(player: &Entity<Player>, cx: &mut VisualTestContext) -> Vec<u64> {
    player.read_with(cx, |player, _| {
        let upcoming_entries = player.context_queue().iter();
        upcoming_entries.map(|entry| entry.track.id).collect()
    })
}

fn queued_ids(player: &Entity<Player>, cx: &mut VisualTestContext) -> Vec<u64> {
    player.read_with(cx, |player, _| {
        let queued_entries = player.manual_queue().iter();
        queued_entries.map(|entry| entry.track.id).collect()
    })
}

#[gpui_kit::test]
fn the_order_header_restores_the_playlist_order_and_keeps_it(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10, 9, 100]);
    let (view, window_cx) = open_server_playlist(cx, &server, true);
    click_sort(window_cx, "sort-Name");
    assert_eq!(list_track_ids(&view, window_cx), [10, 100, 9]);

    click_sort(window_cx, "sort-Order");
    assert_eq!(list_track_ids(&view, window_cx), [10, 9, 100]);
    assert_eq!(list_server_indices(&view, window_cx), [0, 1, 2]);
    assert_eq!(view.read_with(window_cx, |view, _| view.sort), None);

    let (view, cx) = open_server_playlist(cx, &server, true);
    cx.run_until_parked();
    assert_eq!(list_track_ids(&view, cx), [10, 9, 100]);
    assert_eq!(view.read_with(cx, |view, _| view.sort), None);
}

#[gpui_kit::test]
fn sorting_the_playing_playlist_reorders_the_rest_of_the_queue(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10, 9, 100, 5]);
    let (view, cx) = open_server_playlist(cx, &server, true);
    let player = view.read_with(cx, |view, _| view.player.clone());
    view.update(cx, |view, cx| view.play_first(cx));
    assert_eq!(upcoming_ids(&player, cx), [9, 100, 5]);

    click_sort(cx, "sort-Name");
    assert_eq!(upcoming_ids(&player, cx), [100, 5, 9]);

    click_sort(cx, "sort-Name");
    assert_eq!(upcoming_ids(&player, cx), [9, 5, 100]);

    click_sort(cx, "sort-Order");
    assert_eq!(upcoming_ids(&player, cx), [9, 100, 5]);
    let current = player.read_with(cx, |player, _| player.current_track().map(|track| track.id));
    assert_eq!(current, Some(10));
}

#[gpui_kit::test]
fn sorting_leaves_the_manually_queued_tracks_where_they_are(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10, 9, 100, 5]);
    let (view, cx) = open_server_playlist(cx, &server, true);
    let player = view.read_with(cx, |view, _| view.player.clone());
    view.update(cx, |view, cx| view.play_first(cx));
    let queued_tracks: Vec<_> = make_tracks().into_iter().skip(1).take(2).collect();
    let manual_ids: Vec<u64> = queued_tracks.iter().map(|track| track.id).collect();
    player.update(cx, |player, cx| player.add_to_queue(queued_tracks, cx));

    click_sort(cx, "sort-Name");

    assert_eq!(queued_ids(&player, cx), manual_ids);
    assert_eq!(upcoming_ids(&player, cx), [100, 5, 9]);
}

fn resize(cx: &mut VisualTestContext, width: f32, height: f32) {
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| {
            layout.apply_viewport_size(
                gpui_kit::size(gpui_kit::px(width), gpui_kit::px(height)),
                cx,
            )
        })
    });
    redraw(cx);
}

#[gpui_kit::test]
fn the_sort_menu_replaces_the_column_headers_on_mobile(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10, 9, 100]);
    let (view, cx) = open_server_playlist(cx, &server, true);
    assert!(cx.debug_bounds("track-sort-button").is_none());
    assert!(cx.debug_bounds("sort-Name").is_some());

    resize(cx, 500., 900.);
    assert!(cx.debug_bounds("sort-Name").is_none());
    click_sort(cx, "track-sort-button");
    for option in [
        "sort-option-Order",
        "sort-option-Name",
        "sort-option-Artist",
        "sort-option-Album",
        "sort-option-Date",
        "sort-option-Length",
    ] {
        assert!(cx.debug_bounds(option).is_some(), "{option}");
    }

    click_sort(cx, "sort-option-Name");
    assert_eq!(list_track_ids(&view, cx), [10, 100, 9]);
    assert!(cx.debug_bounds("sort-option-Name").is_none());

    click_sort(cx, "track-sort-button");
    click_sort(cx, "sort-option-Name");
    assert_eq!(list_track_ids(&view, cx), [9, 100, 10]);

    click_sort(cx, "track-sort-button");
    click_sort(cx, "sort-option-Order");
    assert_eq!(list_track_ids(&view, cx), [10, 9, 100]);
}

#[gpui_kit::test]
fn the_sort_menu_offers_the_date_only_for_playlists_that_have_it(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10]);
    let (_, cx) = open_server_playlist(cx, &server, false);
    resize(cx, 500., 900.);

    click_sort(cx, "track-sort-button");

    assert!(cx.debug_bounds("sort-option-Name").is_some());
    assert!(cx.debug_bounds("sort-option-Date").is_none());
}

#[gpui_kit::test]
fn the_playlist_sorting_is_kept_per_playlist(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10, 9, 100]);
    let (_, window_cx) = open_server_playlist(cx, &server, true);
    click_sort(window_cx, "sort-Name");

    let (view, cx) = open_server_playlist(cx, &server, true);

    wait_until(cx, |cx| list_track_ids(&view, cx) == [10, 100, 9]);
}

#[gpui_kit::test]
fn a_sorted_playlist_plays_in_the_sorted_order(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10, 9, 100]);
    let (view, cx) = open_server_playlist(cx, &server, true);
    click_sort(cx, "sort-Name");
    click_sort(cx, "sort-Name");

    view.update(cx, |view, cx| view.play_first(cx));

    let player = view.read_with(cx, |view, _| view.player.clone());
    let current = player.read_with(cx, |player, _| player.current_track().map(|track| track.id));
    assert_eq!(current, Some(9));
}

#[gpui_kit::test]
fn sorting_keeps_the_filter_on_the_matching_rows(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10, 9, 100]);
    let (view, cx) = open_server_playlist(cx, &server, true);
    view.update(cx, |view, _| {
        view.query = "tracks 1".into();
        view.refresh_matches();
    });

    click_sort(cx, "sort-Name");
    assert_eq!(view.read_with(cx, |view, _| view.matches.clone()), [0, 1]);

    click_sort(cx, "sort-Name");
    assert_eq!(view.read_with(cx, |view, _| view.matches.clone()), [1, 2]);
}

#[gpui_kit::test]
fn a_track_removed_from_a_sorted_playlist_renumbers_the_server_indices(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10, 9, 100]);
    let (view, cx) = open_server_playlist(cx, &server, true);
    click_sort(cx, "sort-Name");

    cx.update(|_, cx| {
        Library::global(cx).update(cx, |_, cx| {
            cx.emit(PlaylistItemRemoved {
                uuid: "p".into(),
                index: 1,
            })
        });
    });

    assert_eq!(list_track_ids(&view, cx), [10, 100]);
    assert_eq!(list_server_indices(&view, cx), [0, 1]);
}

#[gpui_kit::test]
fn the_date_added_column_sorts_only_where_it_is_shown(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10]);
    let (_, cx) = open_server_playlist(cx, &server, false);

    assert!(cx.debug_bounds("sort-Name").is_some());
    assert!(cx.debug_bounds("sort-Date").is_none());
}

fn store_sort(cx: &mut TestAppContext, uuid: &str, order: &str) {
    cx.update(|cx| {
        let collection = Library::global(cx).read(cx).collection().clone();
        let value = serde_json::json!({ "order": order, "direction": "ASC" });
        collection
            .store()
            .set_preference(&format!("track-sort-playlist-{uuid}"), &value)
            .unwrap();
    });
}

pub(super) fn make_view(cx: &mut TestAppContext, is_user_playlist: bool) -> Entity<PlaylistView> {
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let playlist = PlaylistSummary {
        uuid: "p".into(),
        title: "Road".into(),
        ..Default::default()
    };
    cx.new(|cx| PlaylistView::new(playlist, is_user_playlist, player, cx))
}

#[gpui_kit::test]
fn a_click_before_the_saved_sorting_is_read_wins(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    store_sort(cx, "p", "NAME");
    let view = make_view(cx, true);

    view.update(cx, |view, cx| view.sort_by(SortColumn::Length, cx));
    cx.run_until_parked();

    assert_eq!(
        view.read_with(cx, |view, _| view.sort.map(|sort| sort.column)),
        Some(SortColumn::Length)
    );
}

#[gpui_kit::test]
fn a_saved_date_sorting_is_ignored_where_the_column_is_hidden(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    store_sort(cx, "p", "DATE");
    let view = make_view(cx, false);

    cx.run_until_parked();

    assert_eq!(view.read_with(cx, |view, _| view.sort), None);
}

#[gpui_kit::test]
fn pages_that_arrive_after_playback_started_join_the_queue_in_the_sorted_order(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10, 9, 100]);
    let view = make_view(cx, true);
    let player = view.read_with(cx, |view, _| view.player.clone());
    let harness = cx.new(|_| Harness {
        playlist_view: view.clone(),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    view.update(cx, |view, cx| {
        view.sort = Some(TrackSort::default().toggle(SortColumn::Name));
        view.is_loading = true;
        let mut track = make_tracks().remove(0);
        track.id = 10;
        view.tracks = vec![track];
        view.play_from(0, cx);
        view.load_tracks(cx);
    });

    wait_until(cx, |cx| view.read_with(cx, |view, _| !view.is_loading));
    player.update(cx, |player, cx| player.play_next(cx));

    assert_eq!(
        player.read_with(cx, |player, _| player.current_track().map(|track| track.id)),
        Some(100)
    );
}
