use fake_tidal::Fault;
use gpui_kit::TestAppContext;

use super::{list_track_ids, open_server_playlist};
use crate::collection::test_support::{connect_library, wait_until};
use crate::collection::{Library, PlaylistItemRemoved};

#[gpui_kit::test]
fn a_playlist_cut_short_while_loading_says_so(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let items: Vec<u64> = (1..=150).collect();
    server.state().add_playlist("p", "Road", &items);
    let (view, cx) = open_server_playlist(cx, &server, true);

    view.update(cx, |view, cx| {
        view.tracks.truncate(100);
        view.server_indices.truncate(100);
        view.is_loading = true;
        view.load_tracks(cx);
    });
    server.fail_next("GET", "/playlists/p/items", Fault::Status(500, "{}".into()));
    wait_until(cx, |cx| view.read_with(cx, |view, _| !view.is_loading));

    view.read_with(cx, |view, _| assert!(view.error.is_some()));
}

#[gpui_kit::test]
fn a_reload_of_an_unfinished_list_keeps_feeding_the_queue(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let items: Vec<u64> = (1..=150).collect();
    server.state().add_playlist("p", "Road", &items);
    let (view, cx) = open_server_playlist(cx, &server, true);
    let player = view.read_with(cx, |view, _| view.player.clone());
    view.update(cx, |view, cx| {
        view.tracks.truncate(100);
        view.server_indices.truncate(100);
        view.is_loading = true;
        view.play_from(0, cx);
        view.load_tracks(cx);
    });

    wait_until(cx, |cx| view.read_with(cx, |view, _| !view.is_loading));

    assert_eq!(player.read_with(cx, |player, _| player.queue_len()), 150);
}

#[gpui_kit::test]
fn a_retry_after_a_failed_load_feeds_the_queue_and_reports_failures(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let items: Vec<u64> = (1..=150).collect();
    server.state().add_playlist("p", "Road", &items);
    let (view, cx) = open_server_playlist(cx, &server, true);
    let player = view.read_with(cx, |view, _| view.player.clone());
    let fail_next = || {
        let fault = Fault::Status(500, "{}".into());
        server.fail_next("GET", "/playlists/p/items", fault);
    };
    fail_next();
    view.update(cx, |view, cx| {
        view.tracks.clear();
        view.server_indices.clear();
        view.error = None;
        view.load_tracks(cx);
    });
    wait_until(cx, |cx| view.read_with(cx, |view, _| view.error.is_some()));

    let first_page = server.hold_next("GET", "/playlists/p/items");
    let second_page = server.hold_next("GET", "/playlists/p/items");
    view.update(cx, |view, cx| view.load_tracks(cx));
    first_page.release();
    wait_until(cx, |cx| list_track_ids(&view, cx).len() == 100);
    view.update(cx, |view, cx| view.play_from(0, cx));
    second_page.release();
    wait_until(cx, |cx| list_track_ids(&view, cx).len() == 150);

    assert_eq!(player.read_with(cx, |player, _| player.queue_len()), 150);
}

#[gpui_kit::test]
fn a_track_removed_while_loading_does_not_come_back(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let items: Vec<u64> = (1..=150).collect();
    server.state().add_playlist("p", "Road", &items);
    let (view, cx) = open_server_playlist(cx, &server, true);
    let first_page = server.hold_next("GET", "/playlists/p/items");
    let second_page = server.hold_next("GET", "/playlists/p/items");
    view.update(cx, |view, cx| {
        view.tracks.clear();
        view.server_indices.clear();
        view.is_loading = true;
        view.load_tracks(cx);
    });
    first_page.release();
    wait_until(cx, |cx| list_track_ids(&view, cx).len() == 100);

    server.state().edit_playlist("p", |playlist| {
        playlist.items.remove(4);
    });
    cx.update(|_, cx| {
        Library::global(cx).update(cx, |_, cx| {
            cx.emit(PlaylistItemRemoved {
                uuid: "p".into(),
                index: 4,
            })
        });
    });
    second_page.release();
    wait_until(cx, |cx| view.read_with(cx, |view, _| !view.is_loading));

    let track_ids = list_track_ids(&view, cx);
    assert_eq!(track_ids.len(), 149);
    assert!(!track_ids.contains(&5));
}
