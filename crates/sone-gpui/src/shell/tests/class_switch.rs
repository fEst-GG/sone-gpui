use gpui_kit::{EntityId, TestAppContext, VisualTestContext};
use tidal_client::settings::MotionSettings;

use super::class_motion::{
    jump_to, make_settings, measure_width, open_at, open_layout_at, step, HEIGHT,
};
use super::layout_class::resize;
use crate::animation::Motion;
use crate::redraw::count_renders;

const RAIL_SWITCH_RENDERS: usize = 2;
const SHELL_SWITCH_RENDERS: usize = 2;

fn assert_switches_at_once(cx: &mut VisualTestContext) {
    assert_eq!(measure_width(cx, "sidebar-overlay"), None);
    assert_eq!(measure_width(cx, "sidebar"), Some(240.));
    assert!(cx.debug_bounds("content-veil").is_none());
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

    assert_eq!(measure_width(cx, "sidebar-overlay"), Some(280.));
    assert!(cx.debug_bounds("content-veil").is_some());
    step(cx, 400);
    assert_eq!(measure_width(cx, "sidebar-overlay"), None);
    assert_eq!(measure_width(cx, "sidebar"), Some(240.));
}

#[gpui_kit::test]
fn dragging_back_and_forth_across_a_threshold_keeps_the_sidebar_continuous(
    cx: &mut TestAppContext,
) {
    let cx = open_at(cx, 1240., make_settings(500));
    let mut reached_widths = Vec::new();
    for width in [1090., 1130., 1090., 1130., 1090., 1130.] {
        let before = measure_width(cx, "sidebar-overlay").unwrap_or(280.);
        jump_to(cx, width);
        let after = measure_width(cx, "sidebar-overlay").unwrap_or(280.);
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
    assert_eq!(measure_width(cx, "sidebar-overlay"), None);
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

pub(super) fn count_view_renders(views: &[EntityId], cx: &mut VisualTestContext) -> Vec<usize> {
    cx.update(|_, cx| views.iter().map(|view| count_renders(*view, cx)).collect())
}

fn count_switch_renders(
    lists: &[EntityId],
    widths: [f32; 2],
    settings: MotionSettings,
    cx: &mut VisualTestContext,
) -> Vec<usize> {
    cx.update(|_, cx| Motion::apply(settings, cx));
    step(cx, 200);
    let previous_counts = count_view_renders(lists, cx);
    for width in widths {
        jump_to(cx, width);
        for _ in 0..25 {
            step(cx, 16);
        }
    }
    let counts = count_view_renders(lists, cx);
    counts
        .iter()
        .zip(&previous_counts)
        .map(|(count, previous_count)| count - previous_count)
        .collect()
}

#[gpui_kit::test]
fn an_animated_class_change_relayouts_the_lists_at_most_once_more_than_an_instant_one(
    cx: &mut TestAppContext,
) {
    let (layout, cx) = open_layout_at(cx, 1240., make_settings(0));
    let (page, panel, sidebar, player_bar) = layout.read_with(cx, |layout, cx| {
        (
            layout.page_area.entity_id(),
            layout.sidebar.read(cx).panel().entity_id(),
            layout.sidebar.entity_id(),
            layout.player_bar.entity_id(),
        )
    });
    let lists = [page, panel];
    let widths = [1000., 820.];

    let instant_renders = count_switch_renders(&lists, widths, make_settings(0), cx);
    resize(cx, 1240., HEIGHT);
    let animated_renders = count_switch_renders(&lists, widths, MotionSettings::default(), cx);

    assert_eq!(animated_renders[0], instant_renders[0]);
    assert!(
        animated_renders[1] <= instant_renders[1] + RAIL_SWITCH_RENDERS,
        "{animated_renders:?} {instant_renders:?}"
    );
    let views = [page, panel, sidebar, player_bar];
    let settled_counts = count_view_renders(&views, cx);
    for _ in 0..5 {
        step(cx, 16);
    }
    assert_eq!(count_view_renders(&views, cx), settled_counts);
}

#[gpui_kit::test]
fn a_shell_change_relayouts_the_lists_at_most_once_more_than_an_instant_one(
    cx: &mut TestAppContext,
) {
    let (layout, cx) = open_layout_at(cx, 820., make_settings(0));
    let lists = layout.read_with(cx, |layout, cx| {
        [
            layout.page_area.entity_id(),
            layout.sidebar.read(cx).panel().entity_id(),
        ]
    });
    let widths = [600., 820.];

    let instant_renders = count_switch_renders(&lists, widths, make_settings(0), cx);
    resize(cx, 820., HEIGHT);
    let animated_renders = count_switch_renders(&lists, widths, MotionSettings::default(), cx);

    assert_eq!(animated_renders[0], instant_renders[0]);
    assert!(
        animated_renders[1] <= instant_renders[1] + SHELL_SWITCH_RENDERS * widths.len(),
        "{animated_renders:?} {instant_renders:?}"
    );
}
