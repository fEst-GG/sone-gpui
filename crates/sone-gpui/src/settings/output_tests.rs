use std::time::{Duration, Instant};

use gpui_kit::{TestAppContext, VisualTestContext};

use super::setter_tests::{open, open_with, read_stored, Fixture};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::playback::AudioCall;

fn calls(cx: &mut VisualTestContext) -> Vec<AudioCall> {
    cx.update(|_, cx| AppState::global(cx).audio_commands.calls())
}

fn advance_until(
    cx: &mut VisualTestContext,
    mut is_met: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        cx.executor().advance_clock(Duration::from_millis(30));
        cx.run_until_parked();
        if is_met(cx) {
            return;
        }
        std::thread::yield_now();
    }
    panic!("the condition was never met");
}

fn settle(cx: &mut VisualTestContext, fixture: &Fixture) {
    wait_until(cx, |_| !fixture.events.borrow().is_empty());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_normalization_switch_reaches_the_player_and_the_file(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);

    fixture
        .settings
        .update(cx, |settings, cx| {
            settings.set_volume_normalization(true, cx)
        })
        .unwrap();

    wait_until(cx, |cx| read_stored(cx).volume_normalization);
    wait_until(cx, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.is_normalization_enabled())
    });
}

#[gpui_kit::test]
fn bit_perfect_output_refuses_the_normalization_switch(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| {
        settings.exclusive_mode = true;
        settings.bit_perfect = true;
    });

    let result = fixture.settings.update(cx, |settings, cx| {
        settings.set_volume_normalization(true, cx)
    });

    assert!(result.is_err());
    assert!(!read_stored(cx).volume_normalization);
}

#[gpui_kit::test]
fn normalization_cannot_be_switched_while_bit_perfect_is_being_entered(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| settings.volume = 0.4);
    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(true, cx));

    let result = fixture.settings.update(cx, |settings, cx| {
        settings.set_volume_normalization(true, cx)
    });

    assert!(result.is_err());
    advance_until(cx, |cx| {
        calls(cx).contains(&AudioCall::SetBitPerfect { is_enabled: true })
    });
    assert!(!read_stored(cx).volume_normalization);
}

#[gpui_kit::test]
fn gapless_is_forwarded_raw_and_the_player_applies_the_coupling(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| settings.exclusive_mode = true);

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_gapless(false, cx));

    wait_until(cx, |cx| !read_stored(cx).gapless);
    wait_until(cx, |cx| {
        calls(cx).contains(&AudioCall::SetGapless { is_enabled: false })
    });
}

#[gpui_kit::test]
fn exclusive_mode_goes_to_the_audio_engine_with_the_stored_device(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| {
        settings.exclusive_device = Some("hw:1".into());
    });

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_exclusive_mode(true, cx));

    wait_until(cx, |cx| read_stored(cx).exclusive_mode);
    wait_until(cx, |cx| {
        calls(cx).contains(&AudioCall::SetExclusive {
            is_enabled: true,
            device: Some("hw:1".into()),
        })
    });
}

#[gpui_kit::test]
fn a_new_device_is_stored_and_sent_with_the_current_exclusive_state(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| settings.exclusive_mode = true);

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_exclusive_device("hw:2", cx));

    wait_until(cx, |cx| {
        read_stored(cx).exclusive_device.as_deref() == Some("hw:2")
    });
    wait_until(cx, |cx| {
        calls(cx).contains(&AudioCall::SetExclusive {
            is_enabled: true,
            device: Some("hw:2".into()),
        })
    });
}

#[gpui_kit::test]
fn bit_perfect_turns_exclusive_on_and_normalization_off_after_the_volume_reaches_unity(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = open_with(cx, |settings| {
        settings.volume = 0.4;
        settings.volume_normalization = true;
    });

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(true, cx));
    advance_until(cx, |cx| {
        calls(cx).contains(&AudioCall::SetBitPerfect { is_enabled: true })
    });
    let stored = read_stored(cx);
    assert!(stored.exclusive_mode);
    assert!(!stored.volume_normalization);
    let recorded = calls(cx);
    let order = |call: &AudioCall| recorded.iter().position(|recorded| recorded == call);
    let volume = recorded
        .iter()
        .rposition(|call| matches!(call, AudioCall::SetVolume { volume } if *volume == 1.))
        .unwrap();
    let exclusive = order(&AudioCall::SetExclusive {
        is_enabled: true,
        device: None,
    })
    .unwrap();
    let bit_perfect = order(&AudioCall::SetBitPerfect { is_enabled: true }).unwrap();
    assert!(
        volume < exclusive && exclusive < bit_perfect,
        "{recorded:?}"
    );
    assert_eq!(
        fixture.player.read_with(cx, |player, _| player.volume()),
        1.
    );
}

#[gpui_kit::test]
fn leaving_bit_perfect_restores_the_volume_and_the_normalization(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| {
        settings.volume = 0.4;
        settings.volume_normalization = true;
    });
    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(true, cx));
    advance_until(cx, |cx| {
        calls(cx).contains(&AudioCall::SetBitPerfect { is_enabled: true })
    });

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(false, cx));
    advance_until(cx, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.is_normalization_enabled())
    });
    let stored = read_stored(cx);
    assert!(!stored.bit_perfect);
    assert!(stored.exclusive_mode);
    assert_eq!(
        fixture.player.read_with(cx, |player, _| player.volume()),
        0.4
    );
    assert!(fixture
        .player
        .read_with(cx, |player, _| player.is_normalization_enabled()));
}

#[gpui_kit::test]
fn turning_exclusive_off_also_leaves_bit_perfect(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| {
        settings.exclusive_mode = true;
        settings.bit_perfect = true;
    });

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_exclusive_mode(false, cx));

    wait_until(cx, |cx| !read_stored(cx).exclusive_mode);
    let stored = read_stored(cx);
    assert!(!stored.bit_perfect);
    wait_until(cx, |cx| {
        calls(cx).contains(&AudioCall::SetExclusive {
            is_enabled: false,
            device: None,
        })
    });
    let recorded = calls(cx);
    let bit_perfect = recorded
        .iter()
        .position(|call| *call == AudioCall::SetBitPerfect { is_enabled: false })
        .unwrap();
    let exclusive = recorded
        .iter()
        .position(|call| {
            matches!(
                call,
                AudioCall::SetExclusive {
                    is_enabled: false,
                    ..
                }
            )
        })
        .unwrap();
    assert!(bit_perfect < exclusive, "{recorded:?}");
}

#[gpui_kit::test]
fn volume_changes_are_saved_once_after_the_slider_settles(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);

    for step in 1..=5 {
        let volume = 1. - step as f32 * 0.1;
        fixture
            .player
            .update(cx, |player, cx| player.set_volume(volume, cx));
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    assert_eq!(read_stored(cx).volume, 1.);
    assert!(fixture.events.borrow().is_empty());

    cx.executor().advance_clock(Duration::from_millis(600));
    wait_until(cx, |cx| read_stored(cx).volume == 0.5);
    settle(cx, &fixture);

    assert_eq!(fixture.events.borrow().len(), 1);
    assert_eq!(fixture.events.borrow()[0], ["volume"]);
}

#[gpui_kit::test]
fn a_volume_the_bit_perfect_pipeline_never_received_is_not_saved(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| {
        settings.exclusive_mode = true;
        settings.bit_perfect = true;
    });

    fixture
        .player
        .update(cx, |player, cx| player.set_volume(0.3, cx));
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();

    assert_eq!(read_stored(cx).volume, 1.);
    assert!(!calls(cx).contains(&AudioCall::SetVolume { volume: 0.3 }));
}

#[gpui_kit::test]
fn entering_bit_perfect_keeps_the_saved_volume(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| settings.volume = 0.4);

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(true, cx));
    advance_until(cx, |cx| {
        calls(cx).contains(&AudioCall::SetBitPerfect { is_enabled: true })
    });
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();

    assert_eq!(read_stored(cx).volume, 0.4);
}

#[gpui_kit::test]
fn leaving_bit_perfect_after_a_restart_puts_the_saved_volume_on_the_output(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = open_with(cx, |settings| {
        settings.volume = 0.4;
        settings.exclusive_mode = true;
        settings.bit_perfect = true;
    });

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(false, cx));

    advance_until(cx, |cx| {
        calls(cx).contains(&AudioCall::SetVolume { volume: 0.4 })
    });
    assert_eq!(
        fixture.player.read_with(cx, |player, _| player.volume()),
        0.4
    );
}

#[gpui_kit::test]
fn a_second_toggle_during_the_switch_is_ignored(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| settings.volume = 0.4);
    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(true, cx));
    cx.executor().advance_clock(Duration::from_millis(60));
    cx.run_until_parked();

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(true, cx));
    advance_until(cx, |cx| {
        calls(cx).contains(&AudioCall::SetBitPerfect { is_enabled: true })
    });
    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(false, cx));
    advance_until(cx, |cx| {
        calls(cx).contains(&AudioCall::SetBitPerfect { is_enabled: false })
    });
    advance_until(cx, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.volume() == 0.4)
    });
}

#[gpui_kit::test]
fn bit_perfect_that_could_not_be_saved_gives_the_volume_back(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| settings.volume = 0.4);
    let path = cx.update(|_, cx| AppState::global(cx).settings_file.path().to_path_buf());
    std::fs::write(&path, b"SONE\x01 foreign").unwrap();

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(true, cx));

    advance_until(cx, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.volume() == 0.4)
            && calls(cx).contains(&AudioCall::SetVolume { volume: 1. })
    });
    assert!(!calls(cx).contains(&AudioCall::SetBitPerfect { is_enabled: true }));
}
