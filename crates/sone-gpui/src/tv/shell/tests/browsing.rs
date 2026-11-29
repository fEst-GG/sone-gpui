use fake_tidal::{FakeTidal, HeldReply};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{build_albums, build_row, open_tv, press, read_focus, serve_album_tracks, wait_for};
use crate::collection::test_support::{wait_until, PLAYBACK_MANIFEST_QUERY};
use crate::navigation::{AppView, PlaylistSummary};
use crate::pages::test_support::store_loved_tracks;
use crate::playback::Player;
use crate::tv::TvShell;

fn hold_streams(server: &FakeTidal) -> [HeldReply; 3] {
    [(); 3].map(|_| server.hold_next("GET", PLAYBACK_MANIFEST_QUERY))
}

fn read_current_track(player: &Entity<Player>, cx: &mut VisualTestContext) -> Option<u64> {
    player.read_with(cx, |player, _| player.current_track().map(|track| track.id))
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn open_view(shell: &Entity<TvShell>, view: AppView, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| shell.open(view, cx));
}

fn build_track(id: u64) -> Value {
    json!({
        "id": id,
        "title": format!("Hit {id}"),
        "duration": 200,
        "artist": { "id": 5, "name": "Daft" },
        "album": { "id": 1, "title": "Album 1" },
    })
}

fn serve_artist(server: &FakeTidal) {
    serve_artist_sections(server, true);
}

fn serve_artist_sections(server: &FakeTidal, has_top_tracks: bool) {
    let top_items: Vec<Value> = [51, 52]
        .map(|id| json!({ "type": "TRACK", "data": build_track(id) }))
        .into();
    let albums = json!({
        "title": "Albums",
        "items": [{ "type": "ALBUM", "data": { "id": 1, "title": "Album 1" } }],
    });
    let appears_on = json!({
        "title": "Appears on",
        "items": [{ "type": "TRACK", "data": build_track(61) }],
    });
    let sections = match has_top_tracks {
        true => vec![
            json!({ "title": "Top Tracks", "items": top_items }),
            albums,
            appears_on,
        ],
        false => vec![albums],
    };
    let page = json!({ "item": { "data": { "name": "Daft" } }, "items": sections });
    let top_tracks = json!({ "items": (51..54).map(build_track).collect::<Vec<_>>() });
    let mut state = server.state();
    state.pages.insert("/v2/artist/5".into(), page);
    state
        .pages
        .insert("/v1/artists/5/toptracks".into(), top_tracks);
}

#[gpui_kit::test]
fn an_album_opens_its_tracks_and_enter_plays_from_the_focused_one(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    let _streams = hold_streams(&server);
    let (shell, player, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);

    press(cx, "enter");
    wait_for(cx, "tv-track-2");
    assert!(!is_shown(cx, "tv-track-3"));
    press(cx, "down down enter");
    wait_until(cx, |cx| read_current_track(&player, cx) == Some(12));
    press(cx, "");

    assert!(is_shown(cx, "tv-now-playing-title"));
    press(cx, "escape");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-track-1"));
    let source = player.read_with(cx, |player, _| {
        player
            .source()
            .map(|source| (source.kind.clone(), source.id.clone()))
    });
    assert_eq!(source, Some(("album".into(), "1".into())));
}

#[gpui_kit::test]
fn play_and_shuffle_start_the_whole_list(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    let _streams = hold_streams(&server);
    let (shell, player, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);
    press(cx, "enter");
    wait_for(cx, "tv-list-play");

    press(cx, "right enter");
    wait_until(cx, |cx| read_current_track(&player, cx).is_some());
    let queue_len = player.read_with(cx, |player, _| player.queue_len());
    assert_eq!(queue_len, 3);
    press(cx, "escape");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-list-shuffle"));
    press(cx, "left enter");

    wait_until(cx, |cx| read_current_track(&player, cx) == Some(11));
}

#[gpui_kit::test]
fn loved_tracks_list_the_stored_favorites(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    store_loved_tracks(cx, &server);
    let (shell, _, cx) = open_tv(cx, vec![]);

    open_view(&shell, AppView::Favorites, cx);
    wait_for(cx, "tv-track-1");

    assert!(!is_shown(cx, "tv-track-2"));
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-list-play"));
}

#[gpui_kit::test]
fn an_artist_shows_top_tracks_and_releases_that_open(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    serve_artist(&server);
    let (shell, _, cx) = open_tv(cx, vec![]);
    let artist_view = AppView::Artist {
        artist_id: 5,
        name: "Daft".into(),
    };

    open_view(&shell, artist_view, cx);
    wait_for(cx, "tv-artist-name");
    assert!(is_shown(cx, "tv-artist-track-1"));
    assert!(is_shown(cx, "tv-artist-1-0"));
    press(cx, "down down down");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-artist-0-0"));
    press(cx, "enter");

    wait_for(cx, "tv-track-2");
    press(cx, "escape");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-artist-0-0"));
}

#[gpui_kit::test]
fn top_tracks_opens_every_top_track_of_the_artist(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    serve_artist(&server);
    let (shell, _, cx) = open_tv(cx, vec![]);
    let artist_view = AppView::Artist {
        artist_id: 5,
        name: "Daft".into(),
    };
    open_view(&shell, artist_view, cx);
    wait_for(cx, "tv-artist-name");

    press(cx, "right enter");

    wait_for(cx, "tv-track-2");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-list-play"));
}

#[gpui_kit::test]
fn an_artist_without_top_tracks_offers_the_top_tracks_list(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    serve_artist_sections(&server, false);
    let (shell, _, cx) = open_tv(cx, vec![]);
    let artist_view = AppView::Artist {
        artist_id: 5,
        name: "Daft".into(),
    };

    open_view(&shell, artist_view, cx);
    wait_for(cx, "tv-artist-name");

    assert!(!is_shown(cx, "tv-artist-play"));
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-artist-tracks"));
}

#[gpui_kit::test]
fn an_empty_playlist_says_so(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    server.state().add_playlist("p", "Empty", &[]);
    let (shell, _, cx) = open_tv(cx, vec![]);
    let playlist = AppView::Playlist {
        playlist: PlaylistSummary {
            uuid: "p".into(),
            title: "Empty".into(),
            ..Default::default()
        },
        is_user_playlist: false,
    };

    open_view(&shell, playlist, cx);

    wait_for(cx, "tv-list-empty");
    assert!(!is_shown(cx, "tv-list-play"));
}

#[gpui_kit::test]
fn a_track_card_that_cannot_play_stays_on_home(cx: &mut TestAppContext) {
    let broken_track = json!({ "type": "TRACK", "id": 7, "title": "Broken" });
    let (shell, player, cx) = open_tv(cx, vec![build_row("Tracks", vec![broken_track])]);

    press(cx, "enter");

    assert_eq!(read_current_track(&player, cx), None);
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-home-0-0"));
}

#[gpui_kit::test]
fn a_top_track_that_cannot_play_stays_on_the_artist(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    let mut video = build_track(71);
    video["itemType"] = json!("video");
    let page = json!({
        "item": { "data": { "name": "Daft" } },
        "items": [{ "title": "Top Tracks", "items": [{ "type": "TRACK", "data": video }] }],
    });
    server.state().pages.insert("/v2/artist/5".into(), page);
    let (shell, player, cx) = open_tv(cx, vec![]);
    let artist_view = AppView::Artist {
        artist_id: 5,
        name: "Daft".into(),
    };
    open_view(&shell, artist_view, cx);
    wait_for(cx, "tv-artist-track-0");

    press(cx, "down enter");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-artist-track-0"));
    assert_eq!(read_current_track(&player, cx), None);
    assert!(is_shown(cx, "tv-artist-name"));
}
