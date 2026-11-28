use gpui_kit::{px, Entity, TestAppContext, VisualTestContext};

use super::layout_class::{open_playing_layout, resize};
use super::{click, open_layout, Layout};
use crate::privileges::{OtherDevice, OtherSession};

const WIDE_SIZE: (f32, f32) = (1240., 680.);
const MOBILE_SIZE: (f32, f32) = (620., 680.);
const TINY_SIZE: (f32, f32) = (300., 330.);

fn show_other_device(cx: &mut VisualTestContext) {
    let session = OtherSession {
        device: Some("Kitchen speaker".into()),
        started_at_ms: Some(1_700_000_000_123),
    };
    cx.update(|_, cx| {
        OtherDevice::global(cx).update(cx, |device, cx| device.show(session, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn is_shown(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("other-device-bar").is_some()
}

fn is_session_shown(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| OtherDevice::global(cx).read(cx).session().is_some())
}

fn read_window_height(cx: &mut VisualTestContext) -> gpui_kit::Pixels {
    cx.update(|window, _| window.viewport_size().height)
}

fn is_playing(layout: &Entity<Layout>, cx: &VisualTestContext) -> bool {
    layout.read_with(cx, |layout, cx| layout.player.read(cx).is_playing())
}

#[gpui_kit::test]
fn on_a_wide_window_the_bar_sits_under_the_player_bar_and_covers_nothing(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, WIDE_SIZE.0, WIDE_SIZE.1);
    assert!(!is_shown(cx));
    let sidebar_before = cx.debug_bounds("sidebar").unwrap();

    show_other_device(cx);

    let bar = cx.debug_bounds("other-device-bar").unwrap();
    assert_eq!(bar.bottom(), read_window_height(cx));
    assert_eq!(bar.size.height, px(28.));
    assert_eq!(bar.size.width, px(WIDE_SIZE.0));
    for selector in ["play-pause", "seek-bar", "volume-bar", "sidebar"] {
        let bounds = cx.debug_bounds(selector).unwrap();
        assert!(bounds.bottom() <= bar.top(), "{selector} is covered");
    }
    let sidebar = cx.debug_bounds("sidebar").unwrap();
    assert_eq!(sidebar.size.height, sidebar_before.size.height - px(28.));
}

#[gpui_kit::test]
fn on_a_mobile_window_the_bar_sits_above_the_mini_bar(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, MOBILE_SIZE.0, MOBILE_SIZE.1);

    show_other_device(cx);

    let bar = cx.debug_bounds("other-device-bar").unwrap();
    let mini_bar = cx.debug_bounds("mini-bar").unwrap();
    let tab_bar = cx.debug_bounds("tab-bar").unwrap();
    assert_eq!(bar.bottom(), mini_bar.top());
    assert_eq!(bar.size.height, px(28.));
    assert_eq!(tab_bar.bottom(), read_window_height(cx));
}

#[gpui_kit::test]
fn on_a_mobile_window_without_a_track_the_bar_sits_above_the_tab_bar(cx: &mut TestAppContext) {
    let (_layout, cx) = open_layout(cx);
    resize(cx, MOBILE_SIZE.0, MOBILE_SIZE.1);

    show_other_device(cx);

    let bar = cx.debug_bounds("other-device-bar").unwrap();
    assert_eq!(bar.bottom(), cx.debug_bounds("tab-bar").unwrap().top());
}

#[gpui_kit::test]
fn a_tiny_window_does_not_show_the_bar(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, TINY_SIZE.0, TINY_SIZE.1);

    show_other_device(cx);

    assert!(!is_shown(cx));
}

#[gpui_kit::test]
fn play_here_resumes_the_track_and_hides_the_bar(cx: &mut TestAppContext) {
    let (layout, cx) = open_playing_layout(cx);
    resize(cx, WIDE_SIZE.0, WIDE_SIZE.1);
    layout.update(cx, |layout, cx| {
        layout.player.update(cx, |p, cx| p.pause(cx))
    });
    show_other_device(cx);
    assert!(!is_playing(&layout, cx));

    click(cx, "other-device-play");

    assert!(is_playing(&layout, cx));
    assert!(!is_session_shown(cx));
    assert!(!is_shown(cx));
}

#[gpui_kit::test]
fn the_dismiss_button_hides_the_bar_without_playing(cx: &mut TestAppContext) {
    let (layout, cx) = open_playing_layout(cx);
    resize(cx, WIDE_SIZE.0, WIDE_SIZE.1);
    layout.update(cx, |layout, cx| {
        layout.player.update(cx, |p, cx| p.pause(cx))
    });
    show_other_device(cx);

    click(cx, "other-device-dismiss");

    assert!(!is_shown(cx));
    assert!(!is_playing(&layout, cx));
}

#[gpui_kit::test]
fn without_a_track_the_bar_has_no_play_button(cx: &mut TestAppContext) {
    let (_layout, cx) = open_layout(cx);
    resize(cx, WIDE_SIZE.0, WIDE_SIZE.1);

    show_other_device(cx);

    assert!(is_shown(cx));
    assert!(cx.debug_bounds("other-device-play").is_none());
    assert!(cx.debug_bounds("other-device-dismiss").is_some());
}
