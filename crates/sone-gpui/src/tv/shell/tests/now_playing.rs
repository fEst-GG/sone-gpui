use fake_tidal::{FakeTidal, HeldReply};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{build_row, open_tv, press, read_focus};
use crate::collection::test_support::{connect_library, wait_until, PLAYBACK_MANIFEST_QUERY};
use crate::playback::{PlaybackSource, Player, Repeat};
use crate::video::tests::{find_video_player, open_video, serve_clear_video};
use crate::video::VideoStatus;

pub(super) struct HeldStreams {
    _server: FakeTidal,
    _replies: [HeldReply; 3],
}

pub(super) fn build_track(id: u64) -> Value {
    json!({
        "id": id,
        "title": format!("Track {id}"),
        "duration": 200,
        "artists": [{ "id": 5, "name": "Artist" }],
        "album": { "id": 9, "title": "Album" },
    })
}

pub(super) fn hold_streams(cx: &mut TestAppContext) -> HeldStreams {
    let server = connect_library(cx, |_| {});
    let replies = [(); 3].map(|_| server.hold_next("GET", PLAYBACK_MANIFEST_QUERY));
    HeldStreams {
        _server: server,
        _replies: replies,
    }
}

pub(super) fn read_current_track(
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
) -> Option<u64> {
    player.read_with(cx, |player, _| player.current_track().map(|track| track.id))
}

pub(super) fn start_queue(player: &Entity<Player>, cx: &mut VisualTestContext) {
    let tracks = (1..4)
        .map(|id| serde_json::from_value(build_track(id)).unwrap())
        .collect();
    let source = PlaybackSource {
        kind: "album".into(),
        id: "9".into(),
        name: "Album".into(),
    };
    player.update(cx, |player, cx| player.play_queue(tracks, 0, source, cx));
    wait_until(cx, |cx| read_current_track(player, cx) == Some(1));
}

#[gpui_kit::test]
fn enter_on_a_track_plays_its_row_and_shows_now_playing(cx: &mut TestAppContext) {
    let _streams = hold_streams(cx);
    let tracks = (1..4).map(build_track).collect();
    let (shell, player, cx) = open_tv(cx, vec![build_row("Tracks", tracks)]);

    press(cx, "right enter");
    wait_until(cx, |cx| read_current_track(&player, cx) == Some(2));
    press(cx, "");

    assert!(cx.debug_bounds("tv-now-playing-title").is_some());
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-play"));
    press(cx, "escape");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-home-0-1"));
}

#[gpui_kit::test]
fn a_shortcut_track_plays_under_its_section_name(cx: &mut TestAppContext) {
    let _streams = hold_streams(cx);
    let shortcuts = json!({
        "sectionType": "SHORTCUT_LIST",
        "title": "Quick picks",
        "items": (1..3).map(build_track).collect::<Vec<_>>(),
    });
    let (_, player, cx) = open_tv(cx, vec![shortcuts]);

    press(cx, "right enter");
    wait_until(cx, |cx| read_current_track(&player, cx) == Some(1));

    let source = player.read_with(cx, |player, _| {
        player.source().map(|source| source.name.clone())
    });
    assert_eq!(source.as_deref(), Some("Quick picks"));
}

#[gpui_kit::test]
fn the_transport_buttons_act_on_the_player(cx: &mut TestAppContext) {
    let _streams = hold_streams(cx);
    let (shell, player, cx) = open_tv(cx, vec![]);
    start_queue(&player, cx);
    press(cx, "left down down down down down enter");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-play"));

    press(cx, "left left enter");
    assert!(player.read_with(cx, |player, _| player.is_shuffled()));
    press(cx, "right right right right enter");
    assert_eq!(
        player.read_with(cx, |player, _| player.repeat()),
        Repeat::All
    );
    press(cx, "left enter");
    wait_until(cx, |cx| {
        read_current_track(&player, cx).is_some_and(|id| id != 1)
    });
}

#[gpui_kit::test]
fn media_keys_reach_the_player_from_any_screen(cx: &mut TestAppContext) {
    let _streams = hold_streams(cx);
    let (_, player, cx) = open_tv(cx, vec![]);
    start_queue(&player, cx);

    press(cx, "xf86audiolowervolume");
    assert_eq!(player.read_with(cx, |player, _| player.volume()), 0.95);
    press(cx, "xf86audionext");
    wait_until(cx, |cx| read_current_track(&player, cx) == Some(2));
}

#[gpui_kit::test]
fn nothing_playing_offers_the_way_home(cx: &mut TestAppContext) {
    let (shell, _, cx) = open_tv(cx, vec![build_row("First", super::build_albums(1..3))]);

    press(cx, "left down down down down down enter");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-go-home"));
    press(cx, "enter");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-home-0-0"));
}

#[gpui_kit::test]
fn pause_and_seek_keys_act_on_an_open_video(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (_, player, cx) = open_tv(cx, vec![]);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);

    press(cx, "xf86audioforward xf86audiopause");

    let video_state = find_video_player(cx).read_with(cx, |video, _| {
        let session = video.session().unwrap();
        (session.position_secs(), video.is_playing())
    });
    assert_eq!(video_state, (10., false));
    assert_eq!(read_current_track(&player, cx), None);
    press(cx, "enter");
    assert!(find_video_player(cx).read_with(cx, |video, _| video.is_playing()));
}
