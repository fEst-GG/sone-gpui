use gpui_kit::base::Root;
use gpui_kit::{px, size, TestAppContext, VisualTestContext};

use crate::collection::test_support::connect_library;
use crate::now_playing::PLAYER_BAR_HEIGHT;
use crate::privileges::{OtherDevice, OtherSession, OTHER_DEVICE_BAR_HEIGHT};
use crate::toast::{ToastKind, Toaster};

const WINDOW_HEIGHT: f32 = 680.;

fn open_toasts(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let _server = connect_library(cx, |_| {});
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(Toaster::global(cx), window, cx));
    cx.simulate_resize(size(px(1240.), px(WINDOW_HEIGHT)));
    cx.update(|_, cx| Toaster::show("Playback paused", ToastKind::Info, cx));
    redraw(cx);
    cx
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn set_other_device(is_playing_elsewhere: bool, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        OtherDevice::global(cx).update(cx, |device, cx| match is_playing_elsewhere {
            true => device.show(
                OtherSession {
                    device: None,
                    started_at_ms: None,
                },
                cx,
            ),
            false => device.clear(cx),
        })
    });
    redraw(cx);
}

fn read_toast_gap(cx: &mut VisualTestContext) -> f32 {
    let toasts = cx.debug_bounds("toasts").unwrap();
    WINDOW_HEIGHT - f32::from(toasts.bottom())
}

#[gpui_kit::test]
fn a_toast_stays_above_the_player_bar_and_the_other_device_bar(cx: &mut TestAppContext) {
    let cx = open_toasts(cx);
    let gap_without_bar = read_toast_gap(cx);

    set_other_device(true, cx);

    let gap = read_toast_gap(cx);
    assert!(
        gap >= PLAYER_BAR_HEIGHT + OTHER_DEVICE_BAR_HEIGHT,
        "gap {gap}"
    );
    assert_eq!(gap, gap_without_bar + OTHER_DEVICE_BAR_HEIGHT);

    set_other_device(false, cx);

    assert_eq!(read_toast_gap(cx), gap_without_bar);
}
