use gpui_kit::{TestAppContext, VisualTestContext};
use tidal_client::settings::MotionSettings;

use super::class_motion::{jump_to, make_settings, measure_width, open_at, step};

fn assert_switches_at_once(cx: &mut VisualTestContext) {
    assert_eq!(measure_width(cx, "sidebar-slot"), Some(240.));
    assert_eq!(measure_width(cx, "sidebar"), Some(240.));
    assert!(cx.debug_bounds("player-wide-cluster").is_none());
    assert!(cx.debug_bounds("player-compact-cluster").is_some());
}

#[gpui_kit::test]
fn a_class_change_inside_a_resize_stream_glides(cx: &mut TestAppContext) {
    let cx = open_at(cx, 1240., MotionSettings::default());
    jump_to(cx, 1200.);
    step(cx, 16);
    jump_to(cx, 1150.);
    step(cx, 16);

    jump_to(cx, 1000.);

    assert_eq!(measure_width(cx, "sidebar-slot"), Some(280.));
    step(cx, 400);
    assert_eq!(measure_width(cx, "sidebar-slot"), Some(240.));
    assert_eq!(measure_width(cx, "sidebar"), Some(240.));
}

#[gpui_kit::test]
fn dragging_back_and_forth_across_a_threshold_keeps_the_sidebar_continuous(
    cx: &mut TestAppContext,
) {
    let cx = open_at(cx, 1240., make_settings(500));
    let mut reached_widths = Vec::new();
    for width in [1090., 1130., 1090., 1130., 1090., 1130.] {
        let before = measure_width(cx, "sidebar-slot").unwrap();
        jump_to(cx, width);
        let after = measure_width(cx, "sidebar-slot").unwrap();
        assert!(
            (after - before).abs() < 1.,
            "{before} -> {after} at {width}"
        );
        reached_widths.push(after);
        step(cx, 60);
    }

    assert!(
        reached_widths
            .iter()
            .any(|width| *width > 240. && *width < 279.),
        "{reached_widths:?}"
    );
    step(cx, 700);
    assert_eq!(measure_width(cx, "sidebar-slot"), Some(280.));
}

#[gpui_kit::test]
fn reduced_motion_switches_the_class_at_once(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let cx = open_at(cx, 1240., MotionSettings::default());

    jump_to(cx, 1000.);

    assert_switches_at_once(cx);
}

#[gpui_kit::test]
fn a_zero_duration_switches_the_class_at_once(cx: &mut TestAppContext) {
    let cx = open_at(cx, 1240., make_settings(0));

    jump_to(cx, 1000.);

    assert_switches_at_once(cx);
}
