use std::time::Duration;

use gpui_kit::{point, px, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext};
use tidal_client::settings::{MotionCharacter, MotionSettings};

use super::tests::open_tab_with;
use crate::animation::Motion;
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::settings_sheet::tests::{click, draw, press};

const DURATION_BAR: &str = "motion-duration-slider-bar";
const DURATION_PARTS: [&str; 2] = [DURATION_BAR, "motion-duration-slider-knob"];
const STAGGER_PARTS: [&str; 2] = ["motion-stagger-slider-bar", "motion-stagger-slider-knob"];

fn open_motion(cx: &mut TestAppContext) -> &mut VisualTestContext {
    open_motion_with(cx, |_| {})
}

fn open_motion_with(
    cx: &mut TestAppContext,
    edit: impl FnOnce(&mut MotionSettings),
) -> &mut VisualTestContext {
    let (_, cx) = open_tab_with(cx, |settings| edit(&mut settings.motion));
    let content = cx.debug_bounds("settings-content").unwrap();
    cx.simulate_event(ScrollEvent {
        position: content.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-2000.))),
        ..Default::default()
    });
    draw(cx);
    cx
}

fn read_stored(cx: &mut VisualTestContext) -> MotionSettings {
    cx.update(|_, cx| AppState::global(cx).settings_file.load().unwrap().motion)
}

fn click_at_fraction(cx: &mut VisualTestContext, selector: &'static str, fraction: f32) {
    let bar = cx.debug_bounds(selector).expect(selector);
    let x = bar.origin.x + bar.size.width * fraction;
    cx.simulate_click(point(x, bar.center().y), Modifiers::default());
    draw(cx);
}

fn wait_for_stored(cx: &mut VisualTestContext, expected: MotionSettings) {
    wait_until(cx, |cx| read_stored(cx) == expected);
    cx.run_until_parked();
    draw(cx);
}

#[gpui_kit::test]
fn the_motion_group_starts_at_the_defaults(cx: &mut TestAppContext) {
    let cx = open_motion(cx);

    assert!(cx.debug_bounds("setting-row-motion-duration").is_some());
    assert!(cx.debug_bounds("setting-row-motion-stagger").is_some());
    assert!(cx.debug_bounds("motion-character-calm-selected").is_some());
    let bar = cx.debug_bounds(DURATION_BAR).unwrap();
    let knob = cx.debug_bounds("motion-duration-slider-knob").unwrap();
    let expected_x = bar.origin.x + bar.size.width * 0.4;
    assert!((knob.center().x - expected_x).abs() < px(1.));
}

#[gpui_kit::test]
fn the_duration_slider_persists_and_zero_turns_animation_off(cx: &mut TestAppContext) {
    let cx = open_motion(cx);

    click_at_fraction(cx, DURATION_BAR, 0.);
    let expected = MotionSettings {
        duration_ms: 0,
        ..MotionSettings::default()
    };
    wait_for_stored(cx, expected);

    assert_eq!(
        cx.update(|_, cx| Motion::read(cx).duration()),
        Duration::ZERO
    );
    click(cx, "settings-tab-general");
    click(cx, "settings-tab-appearance");
    let bar = cx.debug_bounds(DURATION_BAR).unwrap();
    let knob = cx.debug_bounds("motion-duration-slider-knob").unwrap();
    assert!((knob.center().x - bar.origin.x).abs() < px(1.));
}

#[gpui_kit::test]
fn the_arrow_keys_step_the_duration_by_25_ms(cx: &mut TestAppContext) {
    let cx = open_motion(cx);
    click_at_fraction(cx, DURATION_BAR, 0.5);
    wait_for_stored(
        cx,
        MotionSettings {
            duration_ms: 250,
            ..MotionSettings::default()
        },
    );

    press(cx, "right");

    wait_for_stored(
        cx,
        MotionSettings {
            duration_ms: 275,
            ..MotionSettings::default()
        },
    );
}

#[gpui_kit::test]
fn the_stagger_slider_and_the_character_choice_are_saved(cx: &mut TestAppContext) {
    let cx = open_motion(cx);

    click_at_fraction(cx, "motion-stagger-slider-bar", 0.99);
    click(cx, "motion-character-springy");

    wait_for_stored(
        cx,
        MotionSettings {
            character: MotionCharacter::Springy,
            stagger_percent: 40,
            ..MotionSettings::default()
        },
    );
    assert!(cx
        .debug_bounds("motion-character-springy-selected")
        .is_some());
}

fn measure_knob_fraction(cx: &mut VisualTestContext, [bar, knob]: [&'static str; 2]) -> f32 {
    let bar = cx.debug_bounds(bar).unwrap();
    let knob = cx.debug_bounds(knob).unwrap();
    (knob.center().x - bar.origin.x) / bar.size.width
}

#[gpui_kit::test]
fn a_failed_save_puts_the_slider_back_on_the_stored_duration(cx: &mut TestAppContext) {
    let cx = open_motion(cx);
    let path = cx.update(|_, cx| AppState::global(cx).settings_file.path().to_path_buf());
    std::fs::write(path, b"SONE\x01 foreign").unwrap();

    click_at_fraction(cx, DURATION_BAR, 0.);
    cx.run_until_parked();
    draw(cx);

    let fraction = measure_knob_fraction(cx, DURATION_PARTS);
    assert!((fraction - 0.4).abs() < 0.01, "{fraction}");
    assert_eq!(
        cx.update(|_, cx| Motion::read(cx).duration()),
        Duration::from_millis(200)
    );
}

#[gpui_kit::test]
fn stored_values_beyond_the_range_stay_on_the_track(cx: &mut TestAppContext) {
    let cx = open_motion_with(cx, |motion| {
        motion.duration_ms = 1000;
        motion.stagger_percent = 90;
    });

    for parts in [DURATION_PARTS, STAGGER_PARTS] {
        let fraction = measure_knob_fraction(cx, parts);
        assert!((fraction - 1.).abs() < 0.01, "{parts:?}: {fraction}");
    }
}
