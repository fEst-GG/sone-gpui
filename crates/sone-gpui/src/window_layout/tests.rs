use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{px, size, TestAppContext};

use super::{AdaptiveLayout, LayoutClass, SizeClass};
use crate::animation::Motion;

fn select(width: f32, height: f32, previous_class: Option<SizeClass>) -> SizeClass {
    SizeClass::select(size(px(width), px(height)), previous_class)
}

fn make_class(layout: LayoutClass, is_short: bool, is_cramped: bool) -> SizeClass {
    SizeClass {
        layout,
        is_short,
        is_cramped,
    }
}

#[test]
fn each_window_size_selects_its_class() {
    let cases = [
        ((1920., 1080.), make_class(LayoutClass::Wide, false, false)),
        ((1240., 680.), make_class(LayoutClass::Wide, true, false)),
        ((1278., 698.), make_class(LayoutClass::Wide, true, false)),
        ((940., 1020.), make_class(LayoutClass::Narrow, false, false)),
        ((940., 500.), make_class(LayoutClass::Narrow, true, true)),
        ((840., 700.), make_class(LayoutClass::Rail, true, false)),
        ((620., 680.), make_class(LayoutClass::Mobile, true, false)),
        ((630., 688.), make_class(LayoutClass::Mobile, true, false)),
        ((620., 330.), make_class(LayoutClass::Tiny, true, true)),
        ((300., 330.), make_class(LayoutClass::Tiny, true, true)),
        ((300., 900.), make_class(LayoutClass::Tiny, false, false)),
        ((1400., 300.), make_class(LayoutClass::Tiny, true, true)),
    ];
    for ((width, height), expected_class) in cases {
        assert_eq!(
            select(width, height, None),
            expected_class,
            "{width}x{height}"
        );
    }
}

#[test]
fn tiny_does_not_use_the_mobile_shell() {
    let shell_usage = [
        LayoutClass::Tiny,
        LayoutClass::Mobile,
        LayoutClass::Rail,
        LayoutClass::Narrow,
        LayoutClass::Wide,
    ]
    .map(|class| (class, class.uses_mobile_shell()));
    assert_eq!(
        shell_usage,
        [
            (LayoutClass::Tiny, false),
            (LayoutClass::Mobile, true),
            (LayoutClass::Rail, false),
            (LayoutClass::Narrow, false),
            (LayoutClass::Wide, false),
        ]
    );
}

#[test]
fn a_switch_back_needs_the_margin() {
    let steps = [
        ((1200., 800.), make_class(LayoutClass::Wide, false, false)),
        ((1099., 800.), make_class(LayoutClass::Narrow, false, false)),
        ((1110., 800.), make_class(LayoutClass::Narrow, false, false)),
        ((1124., 800.), make_class(LayoutClass::Wide, false, false)),
        ((1124., 759.), make_class(LayoutClass::Wide, true, false)),
        ((1124., 770.), make_class(LayoutClass::Wide, true, false)),
        ((1124., 784.), make_class(LayoutClass::Wide, false, false)),
        ((899., 784.), make_class(LayoutClass::Rail, false, false)),
        ((910., 784.), make_class(LayoutClass::Rail, false, false)),
        ((924., 784.), make_class(LayoutClass::Narrow, false, false)),
        ((759., 784.), make_class(LayoutClass::Mobile, false, false)),
        ((770., 784.), make_class(LayoutClass::Mobile, false, false)),
        ((784., 784.), make_class(LayoutClass::Rail, false, false)),
        ((420., 400.), make_class(LayoutClass::Mobile, true, true)),
        ((420., 359.), make_class(LayoutClass::Tiny, true, true)),
        ((420., 370.), make_class(LayoutClass::Tiny, true, true)),
        ((424., 384.), make_class(LayoutClass::Mobile, true, true)),
        ((399., 384.), make_class(LayoutClass::Tiny, true, true)),
        ((1200., 370.), make_class(LayoutClass::Tiny, true, true)),
        ((1200., 384.), make_class(LayoutClass::Wide, true, true)),
        ((1200., 559.), make_class(LayoutClass::Wide, true, true)),
        ((1200., 570.), make_class(LayoutClass::Wide, true, true)),
        ((1200., 584.), make_class(LayoutClass::Wide, true, false)),
        ((1200., 570.), make_class(LayoutClass::Wide, true, false)),
        ((1200., 559.), make_class(LayoutClass::Wide, true, true)),
    ];
    let mut previous_class = None;
    for ((width, height), expected_class) in steps {
        let size_class = select(width, height, previous_class);
        assert_eq!(size_class, expected_class, "{width}x{height}");
        previous_class = Some(size_class);
    }
}

#[test]
fn the_sidebar_turns_compact_only_in_cramped_heights() {
    let cases = [
        (1240., 680., true, false),
        (1240., 560., true, false),
        (1240., 540., true, true),
        (1240., 440., true, true),
    ];
    for (width, height, is_short, is_cramped) in cases {
        let size_class = select(width, height, None);
        assert_eq!(
            (size_class.is_short, size_class.is_cramped),
            (is_short, is_cramped),
            "{width}x{height}"
        );
    }
}

#[gpui_kit::test]
fn the_cramped_flag_follows_the_height(cx: &mut TestAppContext) {
    let layout = cx.update(AdaptiveLayout::global);
    let mut flags = Vec::new();
    for height in [680., 540., 570., 600., 570.] {
        layout.update(cx, |layout, cx| {
            layout.apply_viewport_size(size(px(1240.), px(height)), cx)
        });
        flags.push(layout.read_with(cx, |layout, _| (layout.is_short(), layout.is_cramped())));
    }
    assert_eq!(
        flags,
        [
            (true, false),
            (true, true),
            (true, true),
            (true, false),
            (true, false)
        ]
    );
}

#[gpui_kit::test]
fn observers_hear_only_a_class_change(cx: &mut TestAppContext) {
    let layout = cx.update(AdaptiveLayout::global);
    let count = Rc::new(Cell::new(0));
    let _observation = cx.update({
        let count = count.clone();
        |cx| cx.observe(&layout, move |_, _| count.set(count.get() + 1))
    });
    let mut apply = |width: f32, height: f32| {
        layout.update(cx, |layout, cx| {
            layout.apply_viewport_size(size(px(width), px(height)), cx)
        });
        cx.run_until_parked();
    };

    apply(1240., 680.);
    apply(1250., 690.);
    apply(1300., 700.);
    assert_eq!(count.get(), 1);

    apply(620., 680.);
    apply(630., 688.);
    assert_eq!(count.get(), 2);
    let (class, is_short) = layout.read_with(cx, |layout, _| (layout.class(), layout.is_short()));
    assert_eq!((class, is_short), (LayoutClass::Mobile, true));
}

#[gpui_kit::test]
fn the_mobile_shell_check_follows_the_class(cx: &mut TestAppContext) {
    assert!(!cx.update(|cx| AdaptiveLayout::uses_mobile_shell(cx)));
    let layout = cx.update(AdaptiveLayout::global);
    let mut shell_usage = Vec::new();
    for (width, height) in [(620., 680.), (300., 330.), (1240., 680.)] {
        layout.update(cx, |layout, cx| {
            layout.apply_viewport_size(size(px(width), px(height)), cx)
        });
        shell_usage.push(cx.update(|cx| AdaptiveLayout::uses_mobile_shell(cx)));
    }
    assert_eq!(shell_usage, [true, false, false]);
}

#[gpui_kit::test]
fn a_class_change_inside_a_scene_continues_the_veil(cx: &mut TestAppContext) {
    let layout = cx.update(AdaptiveLayout::global);
    let motion = cx.update(|cx| Motion::read(cx));
    let mut resize_after = |pause_ms: u64, width: f32| {
        cx.executor().advance_clock(Duration::from_millis(pause_ms));
        let now = cx.executor().now();
        layout.update(cx, |layout, cx| {
            layout.apply_viewport_size(size(px(width), px(800.)), cx)
        });
        layout.read_with(cx, |layout, _| {
            layout
                .class_change()
                .map(|change| (change.from, change.compute_veil_fraction(motion, now)))
        })
    };

    assert_eq!(resize_after(0, 1240.), None);
    assert_eq!(resize_after(16, 1080.), Some((LayoutClass::Wide, 1.)));
    let (from, veil) = resize_after(150, 1240.).unwrap();
    assert_eq!(from, LayoutClass::Narrow);
    assert!(veil > 0. && veil < 1., "{veil}");
    let (_, veil_after_pause) = resize_after(600, 1000.).unwrap();
    assert_eq!(veil_after_pause, 1.);
}
