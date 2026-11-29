use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{div, Context, IntoElement, Render, TestAppContext, Window};

use tidal_client::settings::{MotionCharacter, MotionSettings};

use super::{Curve, Motion, Segment, Timing, TimingExt, Transition};
use crate::appearance::{ease_drawer, ease_emphasized, ease_in_out, ease_out, ease_standard};

const CURVES: [Curve; 9] = [
    Curve::Standard,
    Curve::Emphasized,
    Curve::Decelerate,
    Curve::Accelerate,
    Curve::InOut,
    Curve::Drawer,
    Curve::Popup,
    Curve::Scroll,
    Curve::Linear,
];

fn make_motion(duration_ms: u32, character: MotionCharacter, stagger_percent: u32) -> Motion {
    Motion {
        settings: MotionSettings {
            duration_ms,
            character,
            stagger_percent,
        },
        is_reduced: false,
    }
}

fn make_calm(duration_ms: u32) -> Motion {
    make_motion(duration_ms, MotionCharacter::Calm, 25)
}

fn is_same_curve(first: fn(f32) -> f32, second: fn(f32) -> f32) -> bool {
    (0..=20).all(|step| (first(step as f32 / 20.) - second(step as f32 / 20.)).abs() < 1e-6)
}

fn convert_to_millis(timing: Timing) -> (u64, u64) {
    let round = |duration: Duration| (duration.as_secs_f64() * 1000.).round() as u64;
    (round(timing.delay), round(timing.duration))
}

fn find_peak(ease: fn(f32) -> f32) -> f32 {
    (0..=400)
        .map(|step| ease(step as f32 / 400.))
        .fold(0., f32::max)
}

#[test]
fn the_duration_scales_every_authored_duration() {
    let base = Duration::from_millis(300);
    assert_eq!(make_calm(200).scale(base), base);
    assert_eq!(make_calm(500).scale(base), Duration::from_millis(750));
    assert_eq!(make_calm(100).scale(base), Duration::from_millis(150));
    assert_eq!(make_calm(0).scale(base), Duration::ZERO);
    let reduced = Motion {
        is_reduced: true,
        ..make_calm(500)
    };
    assert_eq!(reduced.scale(base), Duration::ZERO);
    assert_eq!(reduced.duration(), Duration::ZERO);
}

#[test]
fn calm_keeps_the_authored_curves() {
    let expected: [fn(f32) -> f32; 8] = [
        ease_standard,
        ease_emphasized,
        ease_out,
        ease_in_out,
        ease_drawer,
        |progress| 1. - (1. - progress).powi(5),
        |progress| 1. - (1. - progress).powi(3),
        |progress| progress,
    ];
    let curves = [
        Curve::Standard,
        Curve::Emphasized,
        Curve::Decelerate,
        Curve::InOut,
        Curve::Drawer,
        Curve::Popup,
        Curve::Scroll,
        Curve::Linear,
    ];
    for (curve, ease) in curves.into_iter().zip(expected) {
        assert!(
            is_same_curve(curve.ease(MotionCharacter::Calm), ease),
            "{curve:?}"
        );
    }
    for curve in CURVES {
        assert!(
            find_peak(curve.ease(MotionCharacter::Calm)) <= 1.0001,
            "{curve:?}"
        );
    }
}

#[test]
fn springy_overshoots_only_entering_panels_and_only_slightly() {
    for curve in CURVES {
        let ease = curve.ease(MotionCharacter::Springy);
        let overshoot = find_peak(ease) - 1.;
        match curve {
            Curve::Emphasized | Curve::Drawer | Curve::Popup => {
                assert!((0.008..0.02).contains(&overshoot), "{curve:?}: {overshoot}")
            }
            _ => assert!(
                is_same_curve(ease, curve.ease(MotionCharacter::Calm)),
                "{curve:?}"
            ),
        }
        assert!((ease(1.) - 1.).abs() < 0.001, "{curve:?}");
    }
}

#[test]
fn snappy_curves_get_closer_to_the_end_sooner() {
    for curve in CURVES {
        let (snappy_ease, calm_ease) = (
            curve.ease(MotionCharacter::Snappy),
            curve.ease(MotionCharacter::Calm),
        );
        assert!(find_peak(snappy_ease) <= 1.0001, "{curve:?}");
        assert!(
            (snappy_ease(1.) - 1.).abs() < 0.001 && snappy_ease(0.).abs() < 0.001,
            "{curve:?}"
        );
        match curve {
            Curve::Linear => assert_eq!(snappy_ease(0.4), calm_ease(0.4)),
            Curve::Accelerate => assert!(snappy_ease(0.8) > calm_ease(0.8), "{curve:?}"),
            Curve::InOut => {
                assert!(snappy_ease(0.3) < calm_ease(0.3) && snappy_ease(0.7) > calm_ease(0.7))
            }
            _ => assert!(snappy_ease(0.4) > calm_ease(0.4), "{curve:?}"),
        }
    }
}

#[test]
fn a_retarget_continues_from_the_value_reached() {
    let start = Instant::now();
    let motion = make_calm(200);
    let mut transition = Transition::new(0., Duration::from_millis(100), Curve::Linear);
    transition.retarget(1., motion, start);
    assert_eq!(transition.value(start), 0.);
    let midpoint = start + Duration::from_millis(50);
    assert!((transition.value(midpoint) - 0.5).abs() < 0.001);
    transition.retarget(0., motion, midpoint);
    assert!((transition.value(midpoint) - 0.5).abs() < 0.001);
    assert_eq!(transition.value(midpoint + Duration::from_millis(100)), 0.);
    assert!(transition.is_running(midpoint + Duration::from_millis(10)));
    assert!(!transition.is_running(midpoint + Duration::from_millis(100)));
}

#[test]
fn springy_settles_without_overshoot_when_a_value_shrinks() {
    let start = Instant::now();
    let springy_motion = make_motion(200, MotionCharacter::Springy, 25);
    let mut transition = Transition::new(1., Duration::from_millis(250), Curve::Drawer);
    transition.retarget(0., springy_motion, start);
    let lowest_value = (0..=60)
        .map(|step| transition.value(start + Duration::from_millis(step * 5)))
        .fold(1., f32::min);
    assert_eq!(lowest_value, 0.);
}

#[test]
fn a_retarget_at_zero_duration_lands_at_once() {
    let start = Instant::now();
    let mut transition = Transition::new(0., Duration::from_millis(300), Curve::Standard);
    transition.retarget(1., make_calm(0), start);
    assert_eq!(transition.value(start), 1.);
    assert!(!transition.is_running(start));
}

struct Probe {
    progress: Rc<Cell<f32>>,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let progress = self.progress.clone();
        let timing = Motion::read(cx).timing(Duration::from_millis(200), Curve::Linear);
        div().with_timing("probe", timing, move |element, delta| {
            progress.set(delta);
            element
        })
    }
}

#[gpui_kit::test]
fn an_element_shown_at_zero_duration_does_not_replay_when_the_duration_returns(
    cx: &mut TestAppContext,
) {
    let progress = Rc::new(Cell::new(-1.));
    cx.update(|cx| Motion::apply(make_calm(0).settings, cx));
    let (_, cx) = cx.add_window_view({
        let progress = progress.clone();
        move |_, _| Probe { progress }
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(progress.get(), 1.);

    cx.executor().advance_clock(Duration::from_secs(1));
    cx.update(|_, cx| Motion::apply(make_calm(200).settings, cx));
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx)
    });

    assert_eq!(progress.get(), 1.);
}

#[test]
fn scene_segments_follow_the_stagger() {
    let early_segment = Segment {
        start: 0.,
        end: 0.35,
    };
    let late_segment = Segment {
        start: 0.25,
        end: 0.6,
    };
    let tail_segment = Segment {
        start: 0.55,
        end: 1.,
    };
    let default_motion = make_calm(400);
    assert_eq!(
        convert_to_millis(default_motion.scene_timing(early_segment, Curve::Accelerate)),
        (0, 140)
    );
    assert_eq!(
        convert_to_millis(default_motion.scene_timing(late_segment, Curve::Decelerate)),
        (100, 140)
    );
    let wide_stagger_motion = make_motion(400, MotionCharacter::Calm, 40);
    assert_eq!(
        convert_to_millis(wide_stagger_motion.scene_timing(late_segment, Curve::Decelerate)),
        (160, 140)
    );
    assert_eq!(
        convert_to_millis(wide_stagger_motion.scene_timing(tail_segment, Curve::Decelerate)),
        (220, 180)
    );
    let no_stagger_motion = make_motion(400, MotionCharacter::Calm, 0);
    assert_eq!(
        convert_to_millis(no_stagger_motion.scene_timing(late_segment, Curve::Decelerate)),
        (0, 140)
    );
}

#[test]
fn a_short_scene_plays_every_segment_over_the_whole_duration() {
    let late_segment = Segment {
        start: 0.25,
        end: 0.6,
    };
    let timing = make_calm(125).scene_timing(late_segment, Curve::Accelerate);
    assert_eq!(convert_to_millis(timing), (0, 125));
    assert!(is_same_curve(timing.ease, ease_out));
    let instant_timing = make_calm(0).scene_timing(late_segment, Curve::Standard);
    assert!(instant_timing.length().is_zero());
}

#[test]
fn retarget_with_keeps_continuity_and_scales_the_rest_to_the_distance_left() {
    let start = Instant::now();
    let timing = Timing {
        delay: Duration::from_millis(40),
        duration: Duration::from_millis(200),
        ease: |progress| progress,
    };
    let mut transition = Transition::new(280., Duration::from_millis(300), Curve::Standard);
    transition.retarget_with(240., timing, start);
    assert_eq!(transition.value(start + Duration::from_millis(40)), 280.);
    let reversal = start + Duration::from_millis(90);
    let reached_value = transition.value(reversal);
    assert!((reached_value - 270.).abs() < 0.01);

    transition.retarget_with(280., timing, reversal);

    assert!((transition.value(reversal) - reached_value).abs() < 0.01);
    let (delay, rest) = (Duration::from_millis(10), Duration::from_millis(50));
    assert!((transition.value(reversal + delay + rest / 2) - 275.).abs() < 0.1);
    assert!(transition.is_running(reversal + delay + rest - Duration::from_millis(1)));
    assert!(!transition.is_running(reversal + delay + rest));
    assert_eq!(transition.value(reversal + delay + rest), 280.);
}

#[test]
fn retarget_with_after_a_finished_transition_takes_the_whole_timing() {
    let start = Instant::now();
    let timing = Timing {
        delay: Duration::ZERO,
        duration: Duration::from_millis(200),
        ease: |progress| progress,
    };
    let mut transition = Transition::new(60., Duration::from_millis(300), Curve::Standard);
    transition.retarget_with(240., timing, start);
    let settled = start + Duration::from_millis(500);
    assert_eq!(transition.value(settled), 240.);

    transition.retarget_with(280., timing, settled);

    assert!((transition.value(settled + Duration::from_millis(100)) - 260.).abs() < 0.01);
    assert!(transition.is_running(settled + Duration::from_millis(199)));
}

#[test]
fn retarget_with_after_a_jump_takes_the_whole_timing() {
    let start = Instant::now();
    let timing = Timing {
        delay: Duration::ZERO,
        duration: Duration::from_millis(200),
        ease: |progress| progress,
    };
    let mut transition = Transition::new(240., Duration::from_millis(300), Curve::Standard);
    transition.jump_to(0., start);

    transition.retarget_with(100., timing, start);

    assert!((transition.value(start + Duration::from_millis(100)) - 50.).abs() < 0.01);
}
