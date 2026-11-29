use gpui_kit::{px, size, TestAppContext};
use tidal_client::settings::MotionSettings;

use super::{open_fixture, play_tracks, toggle, view_of, visual_of};
use crate::animation::Motion;
use crate::collection::test_support::wait_until;
use crate::now_playing::test_support::draw;

fn resize(visual: &mut gpui_kit::VisualTestContext, width: f32, height: f32) {
    visual.simulate_resize(size(px(width + 24.), px(height + 24.)));
    draw(visual);
    draw(visual);
}

fn has(visual: &mut gpui_kit::VisualTestContext, selector: &'static str) -> bool {
    visual.debug_bounds(selector).is_some()
}

#[gpui_kit::test]
fn each_narrow_control_appears_at_its_own_width(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let mut visual = visual_of(cx);
    let thresholds = [
        ("mini-next", 260.),
        ("mini-previous", 300.),
        ("mini-volume", 370.),
        ("mini-repeat", 420.),
        ("mini-shuffle", 470.),
        ("mini-share", 520.),
    ];
    for (id, width) in thresholds {
        resize(&mut visual, width - 1., 76.);
        assert!(!has(&mut visual, id), "{id} at {}", width - 1.);
        resize(&mut visual, width, 76.);
        assert!(has(&mut visual, id), "{id} at {width}");
    }
    assert!(has(&mut visual, "mini-play"));
    assert!(has(&mut visual, "mini-heart-false"));
    assert!(!has(&mut visual, "mini-source"));
}

#[gpui_kit::test]
fn the_layout_changes_at_a_container_height_of_100_and_220(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let mut visual = visual_of(cx);

    resize(&mut visual, 348., 99.);
    assert!(!has(&mut visual, "mini-overlay"));
    assert!(!has(&mut visual, "mini-source"));

    resize(&mut visual, 348., 100.);
    assert!(has(&mut visual, "mini-volume"));
    assert!(!has(&mut visual, "mini-overlay"));

    resize(&mut visual, 348., 219.);
    assert!(!has(&mut visual, "mini-overlay"));
    resize(&mut visual, 348., 220.);
    assert!(has(&mut visual, "mini-overlay"));
    assert!(has(&mut visual, "mini-progress-bar"));
}

#[gpui_kit::test]
fn the_compact_layout_keeps_its_extra_controls_for_widths_from_300(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let mut visual = visual_of(cx);

    resize(&mut visual, 299., 172.);
    assert!(!has(&mut visual, "mini-volume") && !has(&mut visual, "mini-share"));
    assert!(has(&mut visual, "mini-shuffle") && has(&mut visual, "mini-repeat"));

    resize(&mut visual, 300., 172.);
    assert!(has(&mut visual, "mini-volume") && has(&mut visual, "mini-share"));

    resize(&mut visual, 300., 125.);
    assert!(!has(&mut visual, "mini-source"));
    resize(&mut visual, 300., 130.);
    assert!(has(&mut visual, "mini-source"));
}

#[gpui_kit::test]
fn the_art_is_square_and_sized_by_the_layout_rules(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let mut visual = visual_of(cx);

    resize(&mut visual, 348., 172.);
    let art = visual.debug_bounds("mini-art").unwrap();
    assert_eq!(art.size.width, art.size.height);
    assert_eq!(f32::from(art.size.width), 114.);

    resize(&mut visual, 500., 76.);
    let art = visual.debug_bounds("mini-art").unwrap();
    assert_eq!(f32::from(art.size.height), 64.);

    resize(&mut visual, 348., 400.);
    let art = visual.debug_bounds("mini-art").unwrap();
    assert_eq!(art.size.width, art.size.height);
    assert!(f32::from(art.size.width) <= 332.);
}

#[gpui_kit::test]
fn the_drag_handle_is_a_strip_on_the_left_when_narrow_and_on_top_otherwise(
    cx: &mut TestAppContext,
) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let mut visual = visual_of(cx);

    resize(&mut visual, 348., 172.);
    let container = visual.debug_bounds("mini-container").unwrap();
    let handle = visual.debug_bounds("mini-drag").unwrap();
    assert_eq!(handle.origin, container.origin);
    assert_eq!(handle.size.width, container.size.width);
    assert_eq!(f32::from(handle.size.height), 16.);

    resize(&mut visual, 348., 76.);
    let container = visual.debug_bounds("mini-container").unwrap();
    let handle = visual.debug_bounds("mini-drag").unwrap();
    assert_eq!(f32::from(handle.size.width), 20.);
    assert_eq!(handle.size.height, container.size.height);
}

#[gpui_kit::test]
fn the_layout_fades_out_and_back_in_when_the_tier_changes(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let view = view_of(&fixture, cx);
    let mut visual = visual_of(cx);
    visual
        .executor()
        .advance_clock(std::time::Duration::from_millis(31));
    visual.run_until_parked();
    assert_eq!(
        view.read_with(&visual, |view, _| view.tier_fade.target()),
        1.
    );

    resize(&mut visual, 348., 76.);
    assert_eq!(
        view.read_with(&visual, |view, _| view.tier_fade.target()),
        0.
    );

    visual
        .executor()
        .advance_clock(std::time::Duration::from_millis(31));
    visual.run_until_parked();
    assert_eq!(
        view.read_with(&visual, |view, _| view.tier_fade.target()),
        1.
    );
}

#[gpui_kit::test]
fn the_layout_switches_tier_without_a_fade_at_zero_duration(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    cx.update(|cx| {
        Motion::apply(
            MotionSettings {
                duration_ms: 0,
                ..MotionSettings::default()
            },
            cx,
        )
    });
    toggle(&fixture, cx);
    let view = view_of(&fixture, cx);
    let mut visual = visual_of(cx);

    resize(&mut visual, 348., 76.);

    assert_eq!(
        view.read_with(&visual, |view, _| view.tier_fade.target()),
        1.
    );
}

#[gpui_kit::test]
fn the_background_tint_follows_the_vibrant_color_of_the_track(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[]);
    play_tracks(
        &fixture,
        cx,
        serde_json::json!([
            { "id": 1, "title": "A", "duration": 100, "album": { "id": 1, "title": "x", "vibrantColor": "#ff0000" } },
            { "id": 2, "title": "B", "duration": 100, "album": { "id": 2, "title": "y", "vibrantColor": "#0000ff" } },
        ]),
        "playlist",
    );
    toggle(&fixture, cx);
    let view = view_of(&fixture, cx);
    let mut visual = visual_of(cx);
    assert_eq!(view.read_with(&visual, |view, _| view.tint_target().r), 1.);

    fixture
        .player
        .update(&mut visual, |player, cx| player.play_next(cx));
    wait_until(&mut visual, |cx| {
        view.read_with(cx, |view, _| view.tint_target().b) == 1.
    });
}

#[gpui_kit::test]
fn the_ai_badge_shows_beside_the_title_of_an_ai_track(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[]);
    play_tracks(
        &fixture,
        cx,
        serde_json::json!([{ "id": 1, "title": "A", "duration": 100, "ai": true }]),
        "playlist",
    );
    toggle(&fixture, cx);
    let mut visual = visual_of(cx);
    assert!(has(&mut visual, "mini-ai"));
}
