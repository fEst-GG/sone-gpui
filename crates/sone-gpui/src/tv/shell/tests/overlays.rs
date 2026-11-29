use gpui_kit::{TestAppContext, VisualTestContext};

use super::now_playing::{hold_streams, start_queue};
use super::playing::{focus, open_now_playing};
use super::{build_albums, build_row, open_tv, press, read_focus, serve_album_tracks, wait_for};
use crate::collection::test_support::connect_library;
use crate::menu::MenuHost;
use crate::navigation::{AppView, ViewSelected};
use crate::signal_path::SignalPathPanel;
use crate::tv::TvMode;
use crate::video::tests::{find_video_player, open_video, serve_clear_video};
use crate::video::VideoStatus;

fn is_menu_open(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open())
}

#[gpui_kit::test]
fn the_menu_key_opens_the_menu_of_the_focused_card(cx: &mut TestAppContext) {
    let (shell, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);

    press(cx, "right menu");
    assert!(is_menu_open(cx));
    press(cx, "escape");

    assert!(!is_menu_open(cx));
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-home-0-1"));
    assert!(cx.update(|_, cx| TvMode::global(cx).read(cx).is_on()));
}

#[gpui_kit::test]
fn the_menu_key_opens_the_menu_of_the_focused_track(cx: &mut TestAppContext) {
    let _server = serve_album_tracks(cx);
    let (_, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);
    press(cx, "enter");
    wait_for(cx, "tv-track-0");

    press(cx, "down menu");

    assert!(is_menu_open(cx));
}

#[gpui_kit::test]
fn a_page_the_menu_opens_shows_as_a_tv_screen(cx: &mut TestAppContext) {
    let _server = serve_album_tracks(cx);
    let (_, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);
    let album = AppView::Album {
        album_id: 2,
        title: "Album 2".into(),
    };

    cx.update(|_, cx| MenuHost::global(cx).update(cx, |_, cx| cx.emit(ViewSelected(album))));

    wait_for(cx, "tv-track-2");
}

#[gpui_kit::test]
fn more_and_signal_path_open_their_panels_and_back_closes_them(cx: &mut TestAppContext) {
    let (_streams, shell, _, cx) = open_now_playing(cx);
    focus(&shell, "tv-more", cx);
    press(cx, "enter");
    assert!(is_menu_open(cx));
    press(cx, "escape");

    focus(&shell, "tv-signal-path", cx);
    press(cx, "enter");
    let is_signal_path_open = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| SignalPathPanel::global(cx).read(cx).is_open())
    };
    assert!(is_signal_path_open(cx));
    press(cx, "escape");

    assert!(!is_signal_path_open(cx));
    assert!(cx.debug_bounds("tv-now-playing-title").is_some());
}

#[gpui_kit::test]
fn the_mini_bar_shows_what_plays_and_opens_now_playing(cx: &mut TestAppContext) {
    let _streams = hold_streams(cx);
    let (shell, player, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);
    assert!(cx.debug_bounds("tv-mini-bar").is_none());
    start_queue(&player, cx);
    press(cx, "");

    press(cx, "down");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-mini-bar"));
    press(cx, "enter");

    assert!(cx.debug_bounds("tv-now-playing-title").is_some());
    assert!(cx.debug_bounds("tv-mini-bar").is_none());
}

#[gpui_kit::test]
fn a_video_opens_full_size_and_left_and_right_seek_it(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (_, _, cx) = open_tv(cx, vec![]);
    serve_clear_video(&server);

    open_video(cx, VideoStatus::Playing);
    press(cx, "right right left");

    let video_state = find_video_player(cx).read_with(cx, |video, _| {
        (
            video.is_maximized(),
            video.session().unwrap().position_secs(),
        )
    });
    assert_eq!(video_state, (true, 10.));
    press(cx, "escape");
    assert!(!find_video_player(cx).read_with(cx, |video, _| video.is_open()));
}

#[gpui_kit::test]
fn arrows_go_to_the_panel_over_a_video_not_to_the_video(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (_, _, cx) = open_tv(cx, vec![]);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    cx.update(|_, cx| SignalPathPanel::global(cx).update(cx, |panel, cx| panel.open(cx)));

    press(cx, "right");

    let position =
        find_video_player(cx).read_with(cx, |video, _| video.session().unwrap().position_secs());
    assert_eq!(position, 0.);
}

#[gpui_kit::test]
fn the_menu_key_on_any_now_playing_control_opens_the_track_menu(cx: &mut TestAppContext) {
    let (_streams, shell, _, cx) = open_now_playing(cx);
    focus(&shell, "tv-like", cx);

    press(cx, "menu");

    assert!(is_menu_open(cx));
}
