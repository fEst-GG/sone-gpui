use std::time::Duration;

use gpui_kit::base::slider::SliderEvent;
use gpui_kit::{point, px, Modifiers, TestAppContext, VisualTestContext};

use super::{draw, find_video_player, open_video, open_view, open_view_entity, serve_clear_video};
use crate::maximized_player::HIDE_DELAY;
use crate::video::VideoStatus;

fn are_controls_hidden(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("video-controls-hidden").is_some()
}

fn maximize(cx: &mut VisualTestContext) {
    find_video_player(cx).update(cx, |video_player, cx| video_player.set_maximized(true, cx));
    draw(cx);
}

fn wait_hide(cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(HIDE_DELAY + Duration::from_millis(1));
    cx.run_until_parked();
    draw(cx);
}

#[gpui_kit::test]
fn the_controls_hide_when_idle_and_a_move_brings_them_back(cx: &mut TestAppContext) {
    let (server, _, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    maximize(cx);
    assert!(!are_controls_hidden(cx));

    wait_hide(cx);
    assert!(are_controls_hidden(cx));

    cx.simulate_mouse_move(point(px(300.), px(300.)), None, Modifiers::default());
    draw(cx);
    assert!(!are_controls_hidden(cx));

    wait_hide(cx);
    assert!(are_controls_hidden(cx));
    cx.simulate_mouse_move(point(px(300.), px(300.)), None, Modifiers::default());
    draw(cx);
    assert!(are_controls_hidden(cx));
}

#[gpui_kit::test]
fn a_seek_drag_keeps_the_controls_up(cx: &mut TestAppContext) {
    let (server, _, view, cx) = open_view_entity(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    maximize(cx);
    let slider = view.read_with(cx, |view, _| view.seek_slider().clone());
    slider.update(cx, |_, cx| cx.emit(SliderEvent::Change(0.5.into())));

    wait_hide(cx);
    assert!(!are_controls_hidden(cx));

    slider.update(cx, |_, cx| cx.emit(SliderEvent::Release(0.5.into())));
    wait_hide(cx);
    assert!(are_controls_hidden(cx));
}

#[gpui_kit::test]
fn the_controls_stay_up_until_the_video_is_maximized(cx: &mut TestAppContext) {
    let (server, _, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    draw(cx);

    wait_hide(cx);
    assert!(!are_controls_hidden(cx));

    maximize(cx);
    wait_hide(cx);
    assert!(are_controls_hidden(cx));

    find_video_player(cx).update(cx, |video_player, cx| video_player.set_maximized(false, cx));
    draw(cx);
    assert!(!are_controls_hidden(cx));
}
