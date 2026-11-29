use std::time::Duration;

use gpui_kit::{px, size, Bounds, Entity, Pixels, TestAppContext, VisualTestContext};
use tidal_client::settings::MotionSettings;

use super::layout_class::{open_playing_layout, resize};
use super::Layout;
use crate::animation::Motion;
use crate::window_layout::AdaptiveLayout;

pub(super) const HEIGHT: f32 = 1000.;
const CRAMPED_HEIGHT: f32 = 540.;
const TRANSPORT: [&str; 3] = ["previous", "play-pause", "next"];

pub(super) fn jump_to(cx: &mut VisualTestContext, width: f32) {
    jump_to_size(cx, width, HEIGHT);
}

pub(super) fn jump_to_size(cx: &mut VisualTestContext, width: f32, height: f32) {
    let viewport = size(px(width), px(height));
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
    });
    cx.simulate_resize(viewport);
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(super) fn step(cx: &mut VisualTestContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

pub(super) fn measure_width(cx: &mut VisualTestContext, selector: &'static str) -> Option<f32> {
    cx.debug_bounds(selector)
        .map(|bounds| f32::from(bounds.size.width))
}

fn measure_transport(cx: &mut VisualTestContext) -> Vec<Bounds<Pixels>> {
    TRANSPORT
        .iter()
        .map(|selector| cx.debug_bounds(selector).expect(selector))
        .collect()
}

pub(super) fn open_at(
    cx: &mut TestAppContext,
    width: f32,
    settings: MotionSettings,
) -> &mut VisualTestContext {
    open_layout_at(cx, width, settings).1
}

pub(super) fn open_layout_at(
    cx: &mut TestAppContext,
    width: f32,
    settings: MotionSettings,
) -> (Entity<Layout>, &mut VisualTestContext) {
    cx.update(|cx| Motion::apply(settings, cx));
    let (layout, cx) = open_playing_layout(cx);
    resize(cx, width, HEIGHT);
    (layout, cx)
}

pub(super) fn make_settings(duration_ms: u32) -> MotionSettings {
    MotionSettings {
        duration_ms,
        ..MotionSettings::default()
    }
}

#[gpui_kit::test]
fn wide_to_narrow_glides_the_sidebar_over_content_already_at_its_final_width(
    cx: &mut TestAppContext,
) {
    let cx = open_at(cx, 1240., MotionSettings::default());

    jump_to(cx, 1000.);

    assert_eq!(measure_width(cx, "sidebar-overlay"), Some(280.));
    assert_eq!(measure_width(cx, "sidebar"), Some(240.));
    let back_bounds = cx.debug_bounds("header-back").unwrap();
    assert_eq!(f32::from(back_bounds.origin.x), 264.);
    assert!(cx.debug_bounds("content-veil").is_some());

    step(cx, 80);
    let width = measure_width(cx, "sidebar-overlay").unwrap();
    assert!(width > 240. && width < 280., "{width}");
    assert_eq!(cx.debug_bounds("header-back"), Some(back_bounds));

    step(cx, 300);
    assert_eq!(measure_width(cx, "sidebar-overlay"), None);
    assert_eq!(measure_width(cx, "sidebar"), Some(240.));
    assert!(cx.debug_bounds("content-veil").is_none());
    assert_eq!(cx.debug_bounds("header-back"), Some(back_bounds));
}

#[gpui_kit::test]
fn the_transport_never_moves_while_the_secondary_buttons_cross_into_the_overflow_slot(
    cx: &mut TestAppContext,
) {
    let cx = open_at(cx, 1240., MotionSettings::default());

    jump_to(cx, 1000.);
    let transport = measure_transport(cx);
    assert!(cx.debug_bounds("player-wide-cluster").is_some());
    assert!(cx.debug_bounds("player-compact-cluster").is_some());
    for _ in 0..20 {
        step(cx, 16);
        assert_eq!(measure_transport(cx), transport);
    }

    assert!(cx.debug_bounds("player-wide-cluster").is_none());
    assert!(cx.debug_bounds("player-compact-cluster").is_some());
    assert!(cx.debug_bounds("player-secondary-slot").is_none());
}

#[gpui_kit::test]
fn narrow_to_rail_veils_the_labels_before_the_width_clips_them(cx: &mut TestAppContext) {
    let cx = open_at(cx, 1000., MotionSettings::default());

    jump_to(cx, 820.);
    assert!(cx.debug_bounds("library-title").is_some());

    step(cx, 40);
    assert!(cx.debug_bounds("library-title").is_some());
    assert!(cx.debug_bounds("sidebar-nav-veil").is_some());
    let width = measure_width(cx, "sidebar-overlay").unwrap();
    assert!(width > 225., "{width}");

    step(cx, 20);
    assert!(cx.debug_bounds("library-title").is_none());
    assert!(measure_width(cx, "sidebar-overlay").unwrap() > 60.);

    step(cx, 300);
    assert_eq!(measure_width(cx, "sidebar-overlay"), None);
    assert_eq!(measure_width(cx, "sidebar"), Some(60.));
    assert!(cx.debug_bounds("sidebar-nav-veil").is_none());
    assert!(cx.debug_bounds("sidebar-panel-veil").is_none());
}

#[gpui_kit::test]
fn rail_to_narrow_reveals_the_labels_once_the_width_has_room(cx: &mut TestAppContext) {
    let cx = open_at(cx, 820., MotionSettings::default());

    jump_to(cx, 1000.);
    assert!(cx.debug_bounds("library-title").is_none());

    step(cx, 60);
    assert!(cx.debug_bounds("library-title").is_some());
    assert!(cx.debug_bounds("sidebar-nav-veil").is_some());

    step(cx, 90);
    assert_eq!(measure_width(cx, "sidebar-overlay"), Some(240.));
    assert!(cx.debug_bounds("sidebar-nav-veil").is_some());

    step(cx, 300);
    assert_eq!(measure_width(cx, "sidebar"), Some(240.));
    assert!(cx.debug_bounds("sidebar-nav-veil").is_none());
    assert!(cx.debug_bounds("sidebar-panel-veil").is_none());
}

#[gpui_kit::test]
fn a_reversal_mid_flight_turns_the_sidebar_around_where_it_is(cx: &mut TestAppContext) {
    let cx = open_at(cx, 1240., make_settings(500));
    jump_to(cx, 1000.);
    step(cx, 150);
    let reached_width = measure_width(cx, "sidebar-overlay").unwrap();
    assert!(
        reached_width > 240. && reached_width < 280.,
        "{reached_width}"
    );

    jump_to(cx, 1240.);

    let turned_width = measure_width(cx, "sidebar-overlay").unwrap();
    assert!(
        (turned_width - reached_width).abs() < 1.,
        "{reached_width} -> {turned_width}"
    );
    step(cx, 500);
    assert_eq!(measure_width(cx, "sidebar"), Some(280.));
    assert_eq!(measure_width(cx, "sidebar-overlay"), None);
}

#[gpui_kit::test]
fn without_stagger_narrow_to_rail_switches_the_panel_in_frame_0(cx: &mut TestAppContext) {
    let settings = MotionSettings {
        stagger_percent: 0,
        ..MotionSettings::default()
    };
    let cx = open_at(cx, 1000., settings);

    jump_to(cx, 820.);

    assert!(cx.debug_bounds("library-title").is_none());
    assert!(cx.debug_bounds("sidebar-panel-veil").is_none());
    assert_eq!(measure_width(cx, "sidebar-overlay"), Some(240.));
}

#[gpui_kit::test]
fn a_cramped_sidebar_veils_only_its_panel(cx: &mut TestAppContext) {
    let cx = open_at(cx, 1000., MotionSettings::default());
    resize(cx, 1000., CRAMPED_HEIGHT);

    jump_to_size(cx, 820., CRAMPED_HEIGHT);
    step(cx, 40);

    assert!(cx.debug_bounds("sidebar-panel-veil").is_some());
    assert!(cx.debug_bounds("sidebar-nav-veil").is_none());
}

#[gpui_kit::test]
fn a_collapse_during_the_glide_keeps_the_content_at_its_final_place(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout_at(cx, 1240., MotionSettings::default());
    jump_to(cx, 1000.);
    step(cx, 80);

    layout.update(cx, |layout, cx| {
        layout
            .sidebar
            .update(cx, |sidebar, cx| sidebar.toggle_collapsed(cx))
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let back_bounds = cx.debug_bounds("header-back").unwrap();
    assert_eq!(f32::from(back_bounds.origin.x), 84.);
    assert!(measure_width(cx, "sidebar-overlay").unwrap() > 60.);
    step(cx, 400);
    assert_eq!(cx.debug_bounds("header-back"), Some(back_bounds));
}

#[gpui_kit::test]
fn the_leaving_wide_cluster_fades_in_place_without_being_cut(cx: &mut TestAppContext) {
    let cx = open_at(cx, 1240., MotionSettings::default());
    jump_to(cx, 1000.);

    for _ in 0..3 {
        let slot = cx.debug_bounds("player-secondary-slot").unwrap();
        let lyrics = cx.debug_bounds("drawer-button-Lyrics-idle").unwrap();
        assert!(lyrics.left() >= slot.left(), "{lyrics:?} {slot:?}");
        step(cx, 16);
    }
}

#[gpui_kit::test]
fn the_cover_art_glides_while_the_bar_padding_narrows(cx: &mut TestAppContext) {
    let cx = open_at(cx, 1240., make_settings(500));
    let steady_x = f32::from(cx.debug_bounds("track-art").unwrap().origin.x);

    jump_to(cx, 1000.);
    let first_x = f32::from(cx.debug_bounds("track-art").unwrap().origin.x);
    step(cx, 250);
    let mid_x = f32::from(cx.debug_bounds("track-art").unwrap().origin.x);
    step(cx, 400);
    let last_x = f32::from(cx.debug_bounds("track-art").unwrap().origin.x);

    assert_eq!(first_x, steady_x);
    assert!(
        mid_x < first_x && mid_x > last_x,
        "{first_x} {mid_x} {last_x}"
    );
    assert_eq!(last_x, steady_x - 8.);
}

#[gpui_kit::test]
fn a_cramped_height_veils_the_sidebar_panel_for_a_moment(cx: &mut TestAppContext) {
    let cx = open_at(cx, 1240., make_settings(500));

    jump_to_size(cx, 1240., CRAMPED_HEIGHT);

    assert!(cx.debug_bounds("sidebar-panel-veil").is_some());
    assert!(cx.debug_bounds("sidebar-nav-veil").is_none());
    step(cx, 700);
    assert!(cx.debug_bounds("sidebar-panel-veil").is_none());
    assert_eq!(measure_width(cx, "sidebar"), Some(280.));
}
