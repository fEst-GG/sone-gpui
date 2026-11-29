use gpui_kit::{TestAppContext, VisualTestContext};
use tidal_client::settings::MotionSettings;

use super::class_motion::{
    jump_to, jump_to_size, make_settings, measure_width, open_at, open_layout_at, step,
};
use crate::now_playing::Drawer;
use crate::redraw::count_renders;

const MOBILE_WIDTH: f32 = 600.;
const RAIL_WIDTH: f32 = 820.;
const TINY_SIZE: (f32, f32) = (300., 330.);
const LEAVING: [&str; 5] = [
    "sidebar-leaving",
    "player-bar-leaving",
    "tab-bar-leaving",
    "mini-bar-leaving",
    "tiny-leaving",
];

fn has(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn top_of(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
    f32::from(cx.debug_bounds(selector).expect(selector).origin.y)
}

fn assert_nothing_leaving(cx: &mut VisualTestContext) {
    for selector in LEAVING {
        assert!(!has(cx, selector), "{selector}");
    }
    assert!(!has(cx, "content-veil"));
}

#[gpui_kit::test]
fn rail_to_mobile_sends_the_rail_and_the_bar_out_and_brings_the_tab_bar_in(
    cx: &mut TestAppContext,
) {
    let cx = open_at(cx, RAIL_WIDTH, make_settings(500));

    jump_to(cx, MOBILE_WIDTH);

    assert!(has(cx, "sidebar-leaving"));
    assert!(has(cx, "player-bar-leaving"));
    assert!(has(cx, "content-veil"));
    let entering_top = top_of(cx, "tab-bar");
    step(cx, 100);
    assert_eq!(measure_width(cx, "sidebar-leaving"), Some(60.));
    step(cx, 600);
    assert_nothing_leaving(cx);
    assert!(entering_top > top_of(cx, "tab-bar"));
}

#[gpui_kit::test]
fn mobile_to_rail_brings_the_rail_and_the_bar_in_and_sends_the_tab_bar_out(
    cx: &mut TestAppContext,
) {
    let cx = open_at(cx, MOBILE_WIDTH, make_settings(500));

    jump_to(cx, RAIL_WIDTH);

    assert!(has(cx, "tab-bar-leaving"));
    assert!(has(cx, "mini-bar-leaving"));
    assert!(has(cx, "sidebar-overlay"));
    assert!(has(cx, "header-actions-leaving"));
    assert!(has(cx, "search-bar"));
    let entering_top = top_of(cx, "play-pause");
    step(cx, 700);
    assert_nothing_leaving(cx);
    assert!(!has(cx, "sidebar-overlay"));
    assert!(entering_top > top_of(cx, "play-pause"));
}

#[gpui_kit::test]
fn a_leaving_tree_that_does_not_fit_the_new_size_is_not_drawn(cx: &mut TestAppContext) {
    let cx = open_at(cx, MOBILE_WIDTH, make_settings(500));

    jump_to_size(cx, TINY_SIZE.0, TINY_SIZE.1);

    assert!(!has(cx, "tab-bar-leaving"));
    assert!(!has(cx, "tab-bar"));
    assert!(!has(cx, "mini-bar"));
    step(cx, 700);
    assert_nothing_leaving(cx);
}

#[gpui_kit::test]
fn tiny_to_mobile_fades_the_tiny_view_out_while_the_mobile_chrome_comes_in(
    cx: &mut TestAppContext,
) {
    let cx = open_at(cx, MOBILE_WIDTH, make_settings(500));
    jump_to_size(cx, TINY_SIZE.0, TINY_SIZE.1);
    step(cx, 700);

    jump_to(cx, MOBILE_WIDTH);

    assert!(has(cx, "tiny-leaving"));
    assert!(has(cx, "tab-bar"));
    step(cx, 700);
    assert_nothing_leaving(cx);
}

#[gpui_kit::test]
fn a_shell_change_inside_a_resize_stream_animates(cx: &mut TestAppContext) {
    let cx = open_at(cx, RAIL_WIDTH, MotionSettings::default());
    jump_to(cx, 780.);
    step(cx, 16);
    jump_to(cx, 770.);
    step(cx, 16);

    jump_to(cx, MOBILE_WIDTH - 100.);

    assert!(has(cx, "sidebar-leaving"));
    assert!(has(cx, "player-bar-leaving"));
}

#[gpui_kit::test]
fn a_shell_change_reversed_mid_flight_settles_on_the_final_tree(cx: &mut TestAppContext) {
    let cx = open_at(cx, RAIL_WIDTH, make_settings(500));
    jump_to(cx, MOBILE_WIDTH);
    step(cx, 150);

    jump_to(cx, RAIL_WIDTH);
    step(cx, 900);

    assert_nothing_leaving(cx);
    assert_eq!(measure_width(cx, "sidebar"), Some(60.));
    assert!(!has(cx, "tab-bar"));
}

fn assert_switches_at_once(cx: &mut VisualTestContext) {
    assert_nothing_leaving(cx);
    assert!(has(cx, "tab-bar"));
}

#[gpui_kit::test]
fn a_zero_duration_switches_the_shell_at_once(cx: &mut TestAppContext) {
    let cx = open_at(cx, RAIL_WIDTH, make_settings(0));

    jump_to(cx, MOBILE_WIDTH);

    assert_switches_at_once(cx);
}

#[gpui_kit::test]
fn reduced_motion_switches_the_shell_at_once(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let cx = open_at(cx, RAIL_WIDTH, MotionSettings::default());

    jump_to(cx, MOBILE_WIDTH);

    assert_switches_at_once(cx);
}

#[gpui_kit::test]
fn frames_run_during_the_shell_scene_and_stop_after_it(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout_at(cx, RAIL_WIDTH, MotionSettings::default());
    let layout_id = layout.entity_id();
    let count = |cx: &mut VisualTestContext| cx.update(|_, cx| count_renders(layout_id, cx));

    jump_to(cx, MOBILE_WIDTH);
    step(cx, 16);
    let started = count(cx);
    step(cx, 16);
    assert!(count(cx) > started);

    step(cx, 400);
    let settled = count(cx);
    for _ in 0..5 {
        step(cx, 16);
    }
    assert_eq!(count(cx), settled);
}

#[gpui_kit::test]
fn the_drawer_morphs_to_the_full_screen_player_instead_of_switching_in_one_frame(
    cx: &mut TestAppContext,
) {
    let cx = open_at(cx, RAIL_WIDTH, make_settings(500));
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    step(cx, 700);
    assert!(has(cx, "drawer-cover"));

    jump_to(cx, MOBILE_WIDTH);
    step(cx, 100);

    assert!(has(cx, "drawer-cover"));
    step(cx, 700);
    assert!(!has(cx, "drawer-cover"));
    assert!(has(cx, "now-playing-drawer"));
}
