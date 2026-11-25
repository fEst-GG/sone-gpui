use std::time::Duration;

use gpui_kit::TestAppContext;

use super::setter_tests::{advance_until, open_with, read_stored};

#[gpui_kit::test]
fn a_volume_changed_right_before_bit_perfect_is_saved_once_it_is_left(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| settings.volume = 0.5);
    fixture
        .player
        .update(cx, |player, cx| player.set_volume(0.8, cx));
    for is_enabled in [true, false] {
        fixture.settings.update(cx, |settings, cx| {
            settings.set_bit_perfect(is_enabled, cx);
        });
        advance_until(cx, |cx| {
            fixture.settings.read_with(cx, |settings, _| {
                settings.get().bit_perfect == is_enabled && !settings.is_output_switching()
            })
        });
    }
    assert_eq!(read_stored(cx).volume, 0.5);

    cx.executor().advance_clock(Duration::from_secs(1));

    advance_until(cx, |cx| read_stored(cx).volume == 0.8);
}
