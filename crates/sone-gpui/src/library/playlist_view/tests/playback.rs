use fake_tidal::FakeTidal;
use gpui_kit::{
    point, px, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext,
    VisualTestContext,
};

use super::{open_playlist, open_server_playlist, redraw};
use crate::collection::test_support::{connect_library, PLAYBACK_MANIFEST_QUERY};
use crate::playback::Player;
use crate::video::VideoPlayer;

fn play_first_row<'a>(
    cx: &'a mut TestAppContext,
    server: &FakeTidal,
) -> (Entity<Player>, &'a mut VisualTestContext) {
    server.state().add_playlist("p", "Road", &[1, 2, 3]);
    let (view, cx) = open_server_playlist(cx, server, true);
    let player = view.read_with(cx, |view, _| view.player.clone());
    click_row(cx, "track-row-0", 1);
    (player, cx)
}

fn click_row(cx: &mut VisualTestContext, row: &'static str, click_count: usize) {
    let position = cx.debug_bounds(row).unwrap().origin + point(px(20.), px(30.));
    cx.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count,
        modifiers: Modifiers::default(),
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        position,
        button: MouseButton::Left,
        click_count,
        modifiers: Modifiers::default(),
    });
    redraw(cx);
}

fn read_playback(player: &Entity<Player>, cx: &mut VisualTestContext) -> (Option<u64>, bool) {
    player.read_with(cx, |player, _| {
        let track_id = player.current_track().map(|track| track.id);
        (track_id, player.is_playing())
    })
}

#[gpui_kit::test]
fn a_click_on_the_playing_row_pauses_and_the_next_one_resumes(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let _held_stream = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);
    let (player, cx) = play_first_row(cx, &server);

    click_row(cx, "track-row-0", 1);
    assert_eq!(read_playback(&player, cx), (Some(1), false));

    click_row(cx, "track-row-0", 1);
    assert_eq!(read_playback(&player, cx), (Some(1), true));
}

#[gpui_kit::test]
fn the_second_click_of_a_double_click_does_not_pause(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let _held_stream = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);
    let (player, cx) = play_first_row(cx, &server);

    click_row(cx, "track-row-0", 2);

    assert_eq!(read_playback(&player, cx), (Some(1), true));
}

#[gpui_kit::test]
fn a_click_on_another_row_plays_it(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let _held_stream = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);
    let (player, cx) = play_first_row(cx, &server);
    let _held_next_stream = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);

    click_row(cx, "track-row-1", 1);

    assert_eq!(read_playback(&player, cx), (Some(2), true));
}

#[gpui_kit::test]
fn the_play_button_of_a_paused_playlist_resumes_it(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let _held_stream = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);
    let (player, cx) = play_first_row(cx, &server);
    click_row(cx, "track-row-0", 1);
    assert_eq!(read_playback(&player, cx), (Some(1), false));

    let button = cx.debug_bounds("playlist-play").unwrap();
    cx.simulate_click(button.center(), Modifiers::default());
    redraw(cx);

    assert_eq!(read_playback(&player, cx), (Some(1), true));
}

#[gpui_kit::test]
fn a_click_on_a_video_row_opens_the_video_and_leaves_the_queue(cx: &mut TestAppContext) {
    let (view, cx) = open_playlist(cx);
    view.update(cx, |view, cx| {
        view.tracks[0].item_type = Some("video".into());
        cx.notify();
    });
    redraw(cx);
    let player = view.read_with(cx, |view, _| view.player.clone());

    click_row(cx, "track-row-0", 1);

    let opened_id = cx.update(|_, cx| {
        let video_player = VideoPlayer::global(cx);
        let id = video_player
            .read(cx)
            .session()
            .map(|session| session.video().id);
        id
    });
    assert_eq!(opened_id, Some(0));
    assert_eq!(read_playback(&player, cx), (None, false));
}
