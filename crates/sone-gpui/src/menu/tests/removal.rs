use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

use super::{
    click, find, is_shown, list_toasts, open_playlist, redraw, right_click, wait_for_toast,
};
use crate::collection::test_support::{connect_library, wait_until};
use crate::toast::ToastKind;

fn remove_row(cx: &mut VisualTestContext, row: &'static str) {
    let position = find(cx, row).center();
    right_click(cx, position);
    click(cx, "menu-RemoveFromPlaylist");
}

#[gpui_kit::test]
fn the_clicked_track_leaves_the_playlist(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10, 20, 30, 20, 40]);

    for (row, expected_items) in [
        ("track-row-3", vec![10, 20, 30, 40]),
        ("track-row-1", vec![10, 30, 40]),
    ] {
        remove_row(cx, row);
        wait_until(cx, |_| {
            server.state().playlists["p"].items == expected_items
        });
        let last_row: &'static str = format!("track-row-{}", expected_items.len()).leak();
        wait_until(cx, |cx| !is_shown(cx, last_row));
    }

    assert!(list_toasts(cx)
        .iter()
        .all(|(kind, _)| *kind == ToastKind::Success));
}

#[gpui_kit::test]
fn a_list_changed_elsewhere_still_loses_the_chosen_entry(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10, 20, 30]);
    server
        .state()
        .edit_playlist("p", |playlist| playlist.items.insert(0, 99));

    remove_row(cx, "track-row-1");

    wait_until(cx, |_| server.state().playlists["p"].items == [99, 10, 30]);
}

#[gpui_kit::test]
fn the_chosen_entry_leaves_behind_an_unavailable_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().unavailable_track_ids = vec![11];
    let cx = open_playlist(cx, &server, &[10, 11, 20, 30]);

    remove_row(cx, "track-row-1");

    wait_until(cx, |_| server.state().playlists["p"].items == [10, 11, 30]);
    wait_until(cx, |cx| !is_shown(cx, "track-row-2"));
}

#[gpui_kit::test]
fn the_chosen_copy_of_a_repeated_track_leaves(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[20, 10, 20]);

    remove_row(cx, "track-row-2");

    wait_until(cx, |_| server.state().playlists["p"].items == [20, 10]);
    wait_until(cx, |cx| !is_shown(cx, "track-row-2"));
}

#[gpui_kit::test]
fn a_sorted_list_loses_the_chosen_entry(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().unavailable_track_ids = vec![11];
    let cx = open_playlist(cx, &server, &[10, 11, 9, 100]);
    click(cx, "sort-Name");

    remove_row(cx, "track-row-1");

    wait_until(cx, |_| server.state().playlists["p"].items == [10, 11, 9]);
    wait_until(cx, |cx| !is_shown(cx, "track-row-2"));
}

#[gpui_kit::test]
fn a_filtered_list_loses_the_chosen_entry(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().unavailable_track_ids = vec![11];
    let cx = open_playlist(cx, &server, &[20, 10, 11, 20]);
    let filter = find(cx, "filter-input").center();
    cx.simulate_click(filter, Modifiers::default());
    cx.simulate_input("tracks 2");
    redraw(cx);

    remove_row(cx, "track-row-2");

    wait_until(cx, |_| server.state().playlists["p"].items == [20, 10, 11]);
    wait_until(cx, |cx| !is_shown(cx, "track-row-2"));
}

#[gpui_kit::test]
fn an_entry_without_an_id_is_refused_and_nothing_is_sent(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().hides_entry_ids = true;
    let cx = open_playlist(cx, &server, &[10, 20]);

    remove_row(cx, "track-row-1");

    wait_for_toast(cx, ToastKind::Error, "Failed to remove track");
    assert!(server.requests_to("DELETE", "/playlists").is_empty());
    assert_eq!(server.state().playlists["p"].items, [10, 20]);
    assert!(is_shown(cx, "track-row-1"));
}
