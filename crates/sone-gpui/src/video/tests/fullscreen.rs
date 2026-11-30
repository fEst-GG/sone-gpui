use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

use super::{draw, find_video_player, open_video, open_view, read_status, serve_clear_video};
use crate::shortcuts::dismiss_topmost;
use crate::video::VideoStatus;

fn is_fullscreen(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.is_fullscreen())
}

fn click_maximize(cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds("video-maximize").unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

#[gpui_kit::test]
fn the_maximize_button_toggles_window_fullscreen(cx: &mut TestAppContext) {
    let (server, _, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    draw(cx);
    assert!(!is_fullscreen(cx));

    click_maximize(cx);
    assert!(is_fullscreen(cx));

    click_maximize(cx);
    assert!(!is_fullscreen(cx));
}

#[gpui_kit::test]
fn escape_and_closing_leave_window_fullscreen(cx: &mut TestAppContext) {
    let (server, _, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    draw(cx);
    click_maximize(cx);
    assert!(is_fullscreen(cx));

    cx.update(dismiss_topmost);
    draw(cx);
    assert!(!is_fullscreen(cx));

    click_maximize(cx);
    assert!(is_fullscreen(cx));
    cx.update(dismiss_topmost);
    cx.update(dismiss_topmost);
    draw(cx);
    assert_eq!(read_status(cx), None);
    assert!(!is_fullscreen(cx));
}

#[gpui_kit::test]
fn a_window_fullscreen_before_the_video_stays_fullscreen(cx: &mut TestAppContext) {
    let (server, _, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    cx.update(|window, _| window.toggle_fullscreen());
    draw(cx);

    click_maximize(cx);
    assert!(is_fullscreen(cx));
    assert!(find_video_player(cx).read_with(cx, |video, _| video.is_maximized()));
    click_maximize(cx);
    assert!(!find_video_player(cx).read_with(cx, |video, _| video.is_maximized()));
    assert!(is_fullscreen(cx));
}
