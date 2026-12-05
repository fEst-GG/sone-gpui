use gpui_kit::TestAppContext;

use super::output_tests::{
    click, is_shown, list_two_devices, open, read_stored, read_toasts, settle,
};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::playback::AudioCall;

#[gpui_kit::test]
fn the_pre_roll_row_shows_only_in_exclusive_mode(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, list_two_devices, |_| {});
    assert!(!is_shown(cx, "user-menu-pre-roll"));

    click(cx, "user-menu-exclusive");
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "user-menu-pre-roll")
    });

    click(cx, "user-menu-exclusive");
    wait_until(cx, |cx| {
        settle(cx);
        !is_shown(cx, "user-menu-pre-roll")
    });
}

#[gpui_kit::test]
fn a_pre_roll_choice_is_stored_and_sent_to_the_engine(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, list_two_devices, |settings| {
        settings.exclusive_mode = true
    });
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });

    click(cx, "pre-roll-select");
    click(cx, "pre-roll-select-option-2");

    wait_until(cx, |cx| read_stored(cx).dac_pre_roll_millis == 1_000);
    wait_until(cx, |cx| {
        cx.update(|_, cx| AppState::global(cx).audio_commands.calls())
            .contains(&AudioCall::SetDacPreRoll {
                pre_roll_millis: 1_000,
            })
    });
    assert_eq!(
        read_toasts(cx),
        ["DAC pre-roll 1 s — takes effect at the next sample-rate change"]
    );
}
