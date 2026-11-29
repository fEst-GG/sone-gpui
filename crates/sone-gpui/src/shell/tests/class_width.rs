use gpui_kit::{TestAppContext, VisualTestContext};
use tidal_client::settings::MotionSettings;

use super::class_motion::{
    jump_to, jump_to_size, make_settings, measure_width, open_at, open_layout_at, step, HEIGHT,
};
use crate::navigation::AppView;
use crate::redraw::count_renders;

const FRAME_MS: u64 = 16;
const FRAME_COUNT: usize = 30;
const MOBILE_WIDTH: f32 = 600.;
const RAIL_WIDTH: f32 = 820.;
const NARROW_WIDTH: f32 = 1000.;
const WIDE_WIDTH: f32 = 1240.;
const TINY_SIZE: (f32, f32) = (300., 330.);
const PANEL_FRAME_RENDERS: usize = 4;

fn slot_width(cx: &mut VisualTestContext) -> f32 {
    measure_width(cx, "sidebar-slot").unwrap_or(0.)
}

fn content_inset(cx: &mut VisualTestContext) -> f32 {
    let slot_right = cx
        .debug_bounds("sidebar-slot")
        .map_or(0., |bounds| f32::from(bounds.right()));
    let content_left = f32::from(cx.debug_bounds("header-back").unwrap().origin.x);
    content_left - slot_right
}

fn collect_widths(cx: &mut VisualTestContext, inset: f32) -> Vec<f32> {
    let mut widths = vec![slot_width(cx)];
    for _ in 0..FRAME_COUNT {
        assert!((content_inset(cx) - inset).abs() < 0.5, "{widths:?}");
        step(cx, FRAME_MS);
        widths.push(slot_width(cx));
    }
    widths
}

fn assert_glide(widths: &[f32], from: f32, to: f32) {
    assert_eq!(widths[0], from, "{widths:?}");
    assert_eq!(*widths.last().unwrap(), to, "{widths:?}");
    assert!(
        widths
            .iter()
            .any(|width| *width > from.min(to) && *width < from.max(to)),
        "{widths:?}"
    );
    let direction = (to - from).signum();
    assert!(
        widths
            .windows(2)
            .all(|pair| (pair[1] - pair[0]) * direction >= 0.),
        "{widths:?}"
    );
}

#[gpui_kit::test]
fn wide_to_narrow_changes_the_sidebar_width_and_the_content_follows(cx: &mut TestAppContext) {
    let cx = open_at(cx, WIDE_WIDTH, MotionSettings::default());
    let inset = content_inset(cx);

    jump_to(cx, NARROW_WIDTH);
    let widths = collect_widths(cx, inset);

    assert_glide(&widths, 280., 240.);
}

#[gpui_kit::test]
fn narrow_to_rail_changes_the_sidebar_width_and_the_content_follows(cx: &mut TestAppContext) {
    let cx = open_at(cx, NARROW_WIDTH, MotionSettings::default());
    let inset = content_inset(cx);

    jump_to(cx, RAIL_WIDTH);
    let widths = collect_widths(cx, inset);

    assert_glide(&widths, 240., 60.);
}

#[gpui_kit::test]
fn rail_to_mobile_shrinks_the_rail_to_nothing_while_the_content_widens(cx: &mut TestAppContext) {
    let cx = open_at(cx, MOBILE_WIDTH, make_settings(500));
    let mobile_inset = content_inset(cx);
    jump_to(cx, RAIL_WIDTH);
    step(cx, 700);

    jump_to(cx, MOBILE_WIDTH);
    let widths = collect_widths(cx, mobile_inset);

    assert_glide(&widths, 60., 0.);
    assert!(cx.debug_bounds("sidebar-slot").is_none());
}

#[gpui_kit::test]
fn mobile_to_rail_grows_the_rail_from_nothing_while_the_content_narrows(cx: &mut TestAppContext) {
    let cx = open_at(cx, RAIL_WIDTH, make_settings(500));
    let rail_inset = content_inset(cx);
    jump_to(cx, MOBILE_WIDTH);
    step(cx, 700);

    jump_to(cx, RAIL_WIDTH);
    let widths = collect_widths(cx, rail_inset);

    assert_glide(&widths, 0., 60.);
}

#[gpui_kit::test]
fn no_veil_darkens_the_content_during_a_width_transition(cx: &mut TestAppContext) {
    let cx = open_at(cx, WIDE_WIDTH, MotionSettings::default());

    for width in [
        NARROW_WIDTH,
        RAIL_WIDTH,
        MOBILE_WIDTH,
        RAIL_WIDTH,
        NARROW_WIDTH,
        WIDE_WIDTH,
    ] {
        jump_to(cx, width);
        for _ in 0..15 {
            assert!(cx.debug_bounds("content-veil").is_none(), "{width}");
            step(cx, FRAME_MS);
        }
    }
}

#[gpui_kit::test]
fn frames_stop_once_the_width_has_settled(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout_at(cx, WIDE_WIDTH, MotionSettings::default());
    let layout_id = layout.entity_id();
    let count = |cx: &mut VisualTestContext| cx.update(|_, cx| count_renders(layout_id, cx));

    let inset = content_inset(cx);

    jump_to(cx, NARROW_WIDTH);
    let widths = collect_widths(cx, inset);

    assert_glide(&widths, 280., 240.);
    let settled = count(cx);
    for _ in 0..5 {
        step(cx, FRAME_MS);
    }
    assert_eq!(count(cx), settled);
}

#[gpui_kit::test]
fn narrow_to_rail_removes_the_labels_before_the_width_shrinks(cx: &mut TestAppContext) {
    let cx = open_at(cx, NARROW_WIDTH, MotionSettings::default());
    jump_to(cx, RAIL_WIDTH);

    let mut is_shrinking = false;
    for _ in 0..FRAME_COUNT {
        let has_labels = cx.debug_bounds("library-title").is_some();
        is_shrinking |= slot_width(cx) < 240.;
        assert!(!(is_shrinking && has_labels), "{}", slot_width(cx));
        step(cx, FRAME_MS);
    }

    assert!(is_shrinking);
}

#[gpui_kit::test]
fn rail_to_narrow_keeps_the_labels_veiled_until_the_width_has_grown(cx: &mut TestAppContext) {
    let cx = open_at(cx, RAIL_WIDTH, MotionSettings::default());
    jump_to(cx, NARROW_WIDTH);

    let mut is_growing = false;
    for _ in 0..FRAME_COUNT {
        let has_labels = cx.debug_bounds("library-title").is_some();
        if slot_width(cx) < 240. {
            is_growing = true;
            assert!(
                !has_labels || cx.debug_bounds("sidebar-nav-veil").is_some(),
                "{}",
                slot_width(cx)
            );
        }
        step(cx, FRAME_MS);
    }

    assert!(is_growing);
    assert!(cx.debug_bounds("sidebar-nav-veil").is_none());
}

#[gpui_kit::test]
fn a_shell_reversal_keeps_the_sidebar_width_continuous(cx: &mut TestAppContext) {
    let cx = open_at(cx, RAIL_WIDTH, make_settings(500));
    jump_to(cx, MOBILE_WIDTH);
    step(cx, 150);
    let reached = slot_width(cx);
    assert!(reached > 0. && reached < 60., "{reached}");

    jump_to(cx, RAIL_WIDTH);

    assert!((slot_width(cx) - reached).abs() < 1.);
    step(cx, 700);
    assert_eq!(slot_width(cx), 60.);
}

#[gpui_kit::test]
fn a_view_change_during_the_hide_keeps_the_rail_whole_while_it_shrinks(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout_at(cx, RAIL_WIDTH, make_settings(500));
    jump_to(cx, MOBILE_WIDTH);
    step(cx, 150);
    let reached = slot_width(cx);

    layout.update(cx, |layout, cx| {
        layout.sidebar.update(cx, |sidebar, cx| {
            sidebar.set_current_view(AppView::Library, cx)
        })
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!((slot_width(cx) - reached).abs() < 1.);
    assert_eq!(measure_width(cx, "sidebar"), Some(60.));
    step(cx, 700);
    assert_eq!(slot_width(cx), 0.);
}

#[gpui_kit::test]
fn tiny_to_rail_grows_the_rail_from_nothing_while_the_content_narrows(cx: &mut TestAppContext) {
    let cx = open_at(cx, RAIL_WIDTH, make_settings(500));
    let rail_inset = content_inset(cx);
    jump_to_size(cx, TINY_SIZE.0, TINY_SIZE.1);
    step(cx, 700);

    jump_to_size(cx, RAIL_WIDTH, HEIGHT);
    let widths = collect_widths(cx, rail_inset);

    assert_glide(&widths, 0., 60.);
}

#[gpui_kit::test]
fn the_library_list_renders_a_bounded_number_of_times_a_frame_while_the_rail_glides(
    cx: &mut TestAppContext,
) {
    let (layout, cx) = open_layout_at(cx, NARROW_WIDTH, MotionSettings::default());
    let panel = layout.read_with(cx, |layout, cx| layout.sidebar.read(cx).panel().entity_id());
    let count = |cx: &mut VisualTestContext| cx.update(|_, cx| count_renders(panel, cx));

    jump_to(cx, RAIL_WIDTH);
    for _ in 0..FRAME_COUNT {
        let before = count(cx);
        step(cx, FRAME_MS);
        assert!(count(cx) - before <= PANEL_FRAME_RENDERS);
    }

    let settled = count(cx);
    step(cx, FRAME_MS);
    assert_eq!(count(cx), settled);
}

#[gpui_kit::test]
fn an_edge_drag_across_the_thresholds_moves_the_sidebar_and_content_a_little_each_frame(
    cx: &mut TestAppContext,
) {
    const DRAG_STEP: f32 = 8.;
    const OPEN_STEP_LIMIT: f32 = 16.;
    const RAIL_STEP_LIMIT: f32 = 64.;
    let cx = open_at(cx, WIDE_WIDTH, MotionSettings::default());
    let narrowing_widths = (0..=48).map(|index| WIDE_WIDTH - DRAG_STEP * index as f32);
    let widening_widths = (0..=48).map(|index| WIDE_WIDTH - 384. + DRAG_STEP * index as f32);
    let mut previous: Option<(f32, f32, f32)> = None;
    let mut widths = Vec::new();

    for window_width in narrowing_widths.chain(widening_widths) {
        jump_to(cx, window_width);
        step(cx, FRAME_MS);
        let slot = slot_width(cx);
        let left = content_inset(cx) + slot;
        let content_width = window_width - slot;
        widths.push(slot);
        if let Some((last_slot, last_left, last_content)) = previous {
            let limit = match slot.min(last_slot) >= 240. {
                true => OPEN_STEP_LIMIT,
                false => RAIL_STEP_LIMIT,
            };
            assert!(
                (slot - last_slot).abs() <= limit,
                "slot {last_slot} -> {slot} at {window_width}"
            );
            assert!((left - last_left).abs() <= limit);
            assert!(
                (content_width - last_content).abs() <= DRAG_STEP + limit,
                "content {last_content} -> {content_width} at {window_width}"
            );
        }
        previous = Some((slot, left, content_width));
    }

    assert!(widths.iter().any(|width| *width > 60. && *width < 240.));
    assert!(widths.iter().any(|width| *width > 240. && *width < 280.));
}
