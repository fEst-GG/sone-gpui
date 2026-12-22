use fake_tidal::Fault;
use gpui_kit::{TestAppContext, VisualTestContext};
use sone_net::proxy::HostCaps;
use sone_net::ProxySettings;
use sone_store::OfflineCollection;
use sone_sync::{SyncMode, SyncScope};

use super::{list_track_ids, open_server_playlist, sync_account};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until};
use crate::collection::{Library, PlaylistItemRemoved};

#[gpui_kit::test]
fn a_playlist_cut_short_while_loading_says_so(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let items: Vec<u64> = (1..=150).collect();
    server.state().add_playlist("p", "Road", &items);
    let (view, cx) = open_server_playlist(cx, true);

    view.update(cx, |view, cx| {
        view.tracks.truncate(100);
        view.positions.truncate(100);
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
    let (view, cx) = open_server_playlist(cx, true);
    let player = view.read_with(cx, |view, _| view.player.clone());
    view.update(cx, |view, cx| {
        view.tracks.truncate(100);
        view.positions.truncate(100);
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
    let (view, cx) = open_server_playlist(cx, true);
    let player = view.read_with(cx, |view, _| view.player.clone());
    let fail_next = || {
        let fault = Fault::Status(500, "{}".into());
        server.fail_next("GET", "/playlists/p/items", fault);
    };
    fail_next();
    view.update(cx, |view, cx| {
        view.tracks.clear();
        view.positions.clear();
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
    let (view, cx) = open_server_playlist(cx, true);
    let first_page = server.hold_next("GET", "/playlists/p/items");
    let second_page = server.hold_next("GET", "/playlists/p/items");
    view.update(cx, |view, cx| {
        view.tracks.clear();
        view.positions.clear();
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
                item_id: "entry-5-0".into(),
            })
        });
    });
    second_page.release();
    wait_until(cx, |cx| view.read_with(cx, |view, _| !view.is_loading));

    let track_ids = list_track_ids(&view, cx);
    assert_eq!(track_ids.len(), 149);
    assert!(!track_ids.contains(&5));
}

fn set_connected(is_connected: bool, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let state = AppState::global(cx);
        match is_connected {
            true => state
                .http
                .apply(&ProxySettings::default(), &HostCaps::assume_all_present())
                .unwrap(),
            false => state.http.block("no route"),
        }
        let collection = state.collection.clone();
        let sync = async move { collection.sync(SyncMode::Delta, SyncScope::All).await };
        state.block_on(sync).ok();
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_stored_list_is_read_again_once_the_connection_is_back(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[1, 2]);
    let (view, cx) = open_server_playlist(cx, true);
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        let playlist = OfflineCollection::Playlist("p".into());
        collection.enable_offline(&playlist).unwrap();
    });
    sync_account(cx);
    set_connected(false, cx);
    view.update(cx, |view, cx| {
        view.tracks.clear();
        view.load_tracks(cx);
    });
    wait_until(cx, |cx| view.read_with(cx, |view, _| view.is_from_store));
    assert_eq!(list_track_ids(&view, cx), [1, 2]);
    assert!(view.read_with(cx, |view, _| view.error.is_none()));

    set_connected(true, cx);

    wait_until(cx, |cx| view.read_with(cx, |view, _| !view.is_from_store));
}

#[gpui_kit::test]
fn a_short_first_page_shows_every_available_track_once_and_in_order(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let items: Vec<u64> = (1..=150).collect();
    server.state().unavailable_track_ids = vec![3, 50];
    server.state().add_playlist("p", "Road", &items);

    let (view, cx) = open_server_playlist(cx, true);

    let expected_ids: Vec<u64> = items
        .into_iter()
        .filter(|id| ![3, 50].contains(id))
        .collect();
    assert_eq!(list_track_ids(&view, cx), expected_ids);
    assert_eq!(server.requested_offsets("/playlists/p/items"), ["0", "100"]);
}

#[gpui_kit::test]
fn an_empty_window_in_the_middle_does_not_end_the_playlist(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let items: Vec<u64> = (1..=250).collect();
    server.state().unavailable_track_ids = (101..=200).collect();
    server.state().add_playlist("p", "Road", &items);

    let (view, cx) = open_server_playlist(cx, true);

    let expected_ids: Vec<u64> = (1..=100).chain(201..=250).collect();
    assert_eq!(list_track_ids(&view, cx), expected_ids);
    assert_eq!(
        server.requested_offsets("/playlists/p/items"),
        ["0", "100", "200"]
    );
}
