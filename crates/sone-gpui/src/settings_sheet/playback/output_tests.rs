use std::sync::atomic::Ordering;

use gpui_kit::TestAppContext;

use super::tests::{
    fail_listing, is_shown, list_none, list_two, list_when_released, open, open_with_devices,
    scroll_to_end, settle, stored, toasts, IS_RELEASED,
};
use crate::collection::test_support::wait_until;
use crate::settings_sheet::tests::click;

#[gpui_kit::test]
fn the_output_group_shows_bit_perfect_and_devices_only_in_exclusive_mode(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, |_| {});
    scroll_to_end(&fixture, cx);
    assert!(is_shown(cx, "exclusive-switch"));
    assert!(!is_shown(cx, "bit-perfect-switch"));
    assert!(!is_shown(cx, "device-select"));

    click(cx, "exclusive-switch");
    cx.run_until_parked();
    wait_until(cx, |cx| stored(cx).exclusive_mode);
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });

    assert!(is_shown(cx, "bit-perfect-switch"));
    assert_eq!(
        toasts(cx),
        ["Exclusive output on — takes effect next track"]
    );
}

#[gpui_kit::test]
fn choosing_a_device_stores_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, |settings| {
        settings.exclusive_mode = true;
        settings.exclusive_device = Some("hw:0".into());
    });
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });
    scroll_to_end(&fixture, cx);

    click(cx, "device-select");
    click(cx, "device-select-option-1");

    wait_until(cx, |cx| {
        stored(cx).exclusive_device.as_deref() == Some("hw:1")
    });
    assert!(!is_shown(cx, "device-select-list"));
}

#[gpui_kit::test]
fn the_device_list_says_when_it_is_loading_empty_or_failed(cx: &mut TestAppContext) {
    IS_RELEASED.store(false, Ordering::SeqCst);
    let (_, cx) = open_with_devices(cx, list_when_released, |settings| {
        settings.exclusive_mode = true
    });
    assert!(is_shown(cx, "device-note"));
    assert!(!is_shown(cx, "device-select"));
    IS_RELEASED.store(true, Ordering::SeqCst);
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });
}

#[gpui_kit::test]
fn an_empty_device_list_is_reported(cx: &mut TestAppContext) {
    let (_, cx) = open_with_devices(cx, list_none, |settings| settings.exclusive_mode = true);
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-note")
    });
    assert!(!is_shown(cx, "device-select"));
}

#[gpui_kit::test]
fn a_failed_device_listing_is_reported(cx: &mut TestAppContext) {
    let (_, cx) = open_with_devices(cx, fail_listing, |settings| settings.exclusive_mode = true);
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-note")
    });
    assert!(!is_shown(cx, "device-select"));
}

#[gpui_kit::test]
fn bit_perfect_switches_on_and_announces_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, |settings| settings.exclusive_mode = true);
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });
    scroll_to_end(&fixture, cx);

    click(cx, "bit-perfect-switch");
    wait_until(cx, |cx| {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(30));
        cx.run_until_parked();
        stored(cx).bit_perfect
    });

    assert!(stored(cx).exclusive_mode);
    assert_eq!(toasts(cx), ["Bit-perfect on — takes effect next track"]);
}

#[gpui_kit::test]
fn turning_exclusive_off_and_on_lists_the_devices_again_after_a_failure(cx: &mut TestAppContext) {
    let (fixture, cx) =
        open_with_devices(cx, fail_listing, |settings| settings.exclusive_mode = true);
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-note")
    });
    fixture
        .settings
        .update(cx, |settings, _| settings.use_test_devices(list_two));
    scroll_to_end(&fixture, cx);

    click(cx, "exclusive-switch");
    wait_until(cx, |cx| !stored(cx).exclusive_mode);
    settle(cx);
    click(cx, "exclusive-switch");

    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });
}
