use fake_tidal::FakeMedia;
use gpui_kit::{AppContext, IntoElement, KeyUpEvent, Keystroke, TestAppContext};
use sone_store::OfflineCollection;

use super::{
    click, cut_connection, enable, is_shown, love, make_player, open_favorites, open_page, redraw,
    restore_connection, wait_until_ready, wait_until_shown,
};
use crate::collection::test_support::{connect_library, wait_until};
use crate::library::PlaylistView;
use crate::navigation::PlaylistSummary;

#[gpui_kit::test]
fn the_loved_tracks_toggle_downloads_and_removes(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let player = make_player(cx);
    let (_, cx) = open_favorites(cx, player);
    love(cx, &server, &[1, 2]);
    assert!(!is_shown(cx, "offline-status"));

    click(cx, "download-toggle-Download");
    wait_until_ready(cx, &[1, 2]);

    wait_until_shown(cx, "download-toggle-Downloaded");
    assert!(is_shown(cx, "download-badge-1-ready"));
    assert!(is_shown(cx, "download-queue"));

    click(cx, "download-toggle-Downloaded");
    assert!(is_shown(cx, "confirm-dialog"));
    click(cx, "confirm-cancel");
    assert!(!is_shown(cx, "confirm-dialog"));
    assert!(is_shown(cx, "download-toggle-Downloaded"));

    click(cx, "download-toggle-Downloaded");
    click(cx, "confirm-delete");
    wait_until_shown(cx, "download-toggle-Download");
    wait_until(cx, |cx| !is_shown(cx, "offline-status"));
    assert!(!is_shown(cx, "download-badge-1-ready"));
}

#[gpui_kit::test]
fn every_row_tells_the_state_of_its_download(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let player = make_player(cx);
    let (_, cx) = open_favorites(cx, player);
    let media = FakeMedia {
        is_protected: true,
        ..FakeMedia::generate(1)
    };
    server.state().media.insert(1, media);
    server.fail_next(
        "GET",
        "trackManifests/2",
        fake_tidal::Fault::Status(503, "{}".into()),
    );
    let held_replies =
        [3, 4].map(|id| server.hold_next("GET", &format!("/media/{id}/FLAC_HIRES/4")));
    love(cx, &server, &[5, 4, 3, 2, 1]);
    enable(cx, OfflineCollection::LovedTracks);

    wait_until_shown(cx, "download-badge-1-unavailable");
    wait_until_shown(cx, "download-badge-2-failed");
    wait_until_shown(cx, "download-badge-3-downloading");
    wait_until_shown(cx, "download-badge-5-queued");
    assert!(is_shown(cx, "download-toggle-Downloading"));

    held_replies.into_iter().for_each(|reply| reply.release());
    wait_until_shown(cx, "download-badge-5-ready");
}

#[gpui_kit::test]
fn all_downloads_are_removed_from_the_sidebar_after_a_confirmation(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let player = make_player(cx);
    let (_, cx) = open_favorites(cx, player);
    love(cx, &server, &[1]);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, &[1]);

    click(cx, "remove-downloads");
    assert!(is_shown(cx, "confirm-dialog"));
    cx.simulate_keystrokes("escape");
    wait_until_ready(cx, &[1]);

    click(cx, "remove-downloads");
    click(cx, "confirm-delete");

    wait_until(cx, |cx| !is_shown(cx, "offline-status"));
    assert!(is_shown(cx, "download-toggle-Download"));
}

#[gpui_kit::test]
fn without_a_connection_only_downloaded_rows_play(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let player = make_player(cx);
    let (_, cx) = open_favorites(cx, player.clone());
    love(cx, &server, &[1]);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, &[1]);
    let media = FakeMedia {
        is_protected: true,
        ..FakeMedia::generate(2)
    };
    server.state().media.insert(2, media);
    love(cx, &server, &[2]);
    wait_until_shown(cx, "download-badge-2-unavailable");
    cut_connection(cx);
    let current_id = |cx: &mut gpui_kit::VisualTestContext| {
        player.read_with(cx, |player, _| player.current_track().map(|track| track.id))
    };

    click(cx, "track-row-3");
    assert_eq!(current_id(cx), None);
    click(cx, "favorites-play");
    assert_eq!(current_id(cx), Some(1));

    restore_connection(cx);
    wait_until(cx, |cx| !is_shown(cx, "offline-notice"));
    crate::collection::test_support::serve_next_legacy_stream(&server, "HIGH");
    click(cx, "track-row-3");
    assert_eq!(current_id(cx), Some(2));
}

#[gpui_kit::test]
fn an_enabled_playlist_opens_without_a_connection(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[1, 2]);
    let player = make_player(cx);
    let playlist = PlaylistSummary {
        uuid: "p".into(),
        title: "Road".into(),
        ..Default::default()
    };
    let view = cx.new(|cx| PlaylistView::new(playlist, true, player, cx));
    let page = view.clone();
    let cx = open_page(cx, Box::new(move || page.clone().into_any_element()));
    enable(cx, OfflineCollection::Playlist("p".into()));
    wait_until_ready(cx, &[1, 2]);
    cut_connection(cx);

    view.update(cx, |view, cx| view.load_tracks(cx));
    wait_until_shown(cx, "track-row-1");
    assert!(is_shown(cx, "playlist-Downloaded"));

    server
        .state()
        .edit_playlist("p", |playlist| playlist.items.push(3));
    restore_connection(cx);
    wait_until_shown(cx, "track-row-2");
}

#[gpui_kit::test]
fn a_toggle_answers_the_keyboard(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let player = make_player(cx);
    let (_, cx) = open_favorites(cx, player);
    love(cx, &server, &[1]);
    let keystroke = Keystroke::parse("enter").unwrap();
    for _ in 0..10 {
        cx.simulate_keystrokes("tab enter");
        cx.simulate_event(KeyUpEvent {
            keystroke: keystroke.clone(),
        });
        redraw(cx);
        if is_shown(cx, "offline-status") {
            break;
        }
    }
    wait_until_ready(cx, &[1]);
}

#[gpui_kit::test]
fn a_list_that_is_not_loaded_is_not_called_downloaded(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[1]);
    let player = make_player(cx);
    let playlist = PlaylistSummary {
        uuid: "p".into(),
        title: "Road".into(),
        ..Default::default()
    };
    let view = cx.new(|cx| PlaylistView::new(playlist, true, player, cx));
    let page = view.clone();
    let cx = open_page(cx, Box::new(move || page.clone().into_any_element()));
    enable(cx, OfflineCollection::Playlist("p".into()));
    wait_until_ready(cx, &[1]);
    let held_pages = [
        server.hold_next("GET", "/playlists/p/items"),
        server.hold_next("GET", "/playlists/p/items"),
    ];
    view.update(cx, |view, cx| view.load_tracks(cx));
    wait_until(cx, |_| server.held_count() >= 1);
    assert!(!is_shown(cx, "playlist-Downloaded"));

    for page in held_pages {
        page.release();
    }

    wait_until_shown(cx, "playlist-Downloaded");
}

#[gpui_kit::test]
fn a_playlist_is_downloaded_only_with_its_cover(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[1]);
    let held_covers = [(); 2].map(|_| server.hold_next("GET", "/images/pl/p/640x640.jpg"));
    let player = make_player(cx);
    let playlist = PlaylistSummary {
        uuid: "p".into(),
        title: "Road".into(),
        ..Default::default()
    };
    let view = cx.new(|cx| PlaylistView::new(playlist, true, player.clone(), cx));
    let page = view.clone();
    let cx = open_page(cx, Box::new(move || page.clone().into_any_element()));
    view.update(cx, |view, cx| view.load_tracks(cx));
    wait_until_shown(cx, "track-row-0");

    enable(cx, OfflineCollection::Playlist("p".into()));

    wait_until_ready(cx, &[1]);
    assert!(is_shown(cx, "playlist-Downloading"));
    assert!(!is_shown(cx, "playlist-Downloaded"));

    held_covers.into_iter().for_each(|reply| reply.release());

    wait_until_shown(cx, "playlist-Downloaded");
}

#[gpui_kit::test]
fn a_row_is_downloading_until_its_cover_is_stored(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let held_covers = [(); 2].map(|_| server.hold_next("GET", "/images/cv/101/160x160.jpg"));
    let player = make_player(cx);
    let (_, cx) = open_favorites(cx, player);
    love(cx, &server, &[1]);

    enable(cx, OfflineCollection::LovedTracks);

    wait_until(cx, |cx| {
        is_shown(cx, "download-badge-1-downloading")
            && cx.update(|_, cx| crate::offline::Downloads::global(cx).read(cx).is_ready(1))
    });
    assert!(!is_shown(cx, "download-badge-1-ready"));
    assert!(is_shown(cx, "download-toggle-Downloading"));

    held_covers.into_iter().for_each(|reply| reply.release());

    wait_until_shown(cx, "download-badge-1-ready");
    wait_until_shown(cx, "download-toggle-Downloaded");
}

#[gpui_kit::test]
fn a_row_whose_cover_the_server_lacks_is_downloaded(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.fail_next(
        "GET",
        "/images/cv/101/160x160.jpg",
        fake_tidal::Fault::Status(404, "{}".into()),
    );
    let player = make_player(cx);
    let (_, cx) = open_favorites(cx, player);
    love(cx, &server, &[1]);

    enable(cx, OfflineCollection::LovedTracks);

    wait_until_shown(cx, "download-badge-1-ready");
    wait_until_shown(cx, "download-toggle-Downloaded");
    assert!(!is_shown(cx, "download-badge-1-failed"));
}
