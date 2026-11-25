use gpui_kit::{point, px, size, Modifiers, MouseButton, TestAppContext};

use super::controls::{click, collect_views, open_mini, read};
use super::{open_fixture, open_main_window, play_tracks, toggle, view_of, visual_of};
use crate::now_playing::test_support::draw;
use crate::playback::notification_tests::count_notifications;
use crate::playback::Repeat;
use crate::toast::{ToastKind, Toaster};

#[gpui_kit::test]
fn a_source_that_cannot_be_opened_is_plain_text(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[]);
    play_tracks(
        &fixture,
        cx,
        serde_json::json!([{ "id": 1, "title": "A", "duration": 100 }]),
        "search",
    );
    toggle(&fixture, cx);
    let mut visual = visual_of(&fixture, cx);
    open_main_window(&fixture, cx);
    let views = collect_views(&mut visual);
    draw(&mut visual);

    click(&mut visual, "mini-source");

    assert!(views.borrow().is_empty());
}

#[gpui_kit::test]
fn the_repeat_one_badge_shows_in_the_compact_layout_and_not_in_the_narrow_one(
    cx: &mut TestAppContext,
) {
    let (fixture, mut visual) = open_mini(cx, &[1], (372., 196.));
    assert!(visual.debug_bounds("mini-repeat-badge").is_none());
    fixture
        .player
        .update(&mut visual, |player, cx| player.set_repeat(Repeat::One, cx));
    draw(&mut visual);
    assert!(visual.debug_bounds("mini-repeat-badge").is_some());

    visual.simulate_resize(size(px(500.), px(100.)));
    draw(&mut visual);
    assert!(visual.debug_bounds("mini-repeat").is_some());
    assert!(visual.debug_bounds("mini-repeat-badge").is_none());
}

#[gpui_kit::test]
fn the_art_overlay_follows_the_pointer_and_its_buttons_work_in_the_full_layout(
    cx: &mut TestAppContext,
) {
    let (fixture, mut visual) = open_mini(cx, &[1, 2], (372., 300.));
    let view = view_of(&fixture, cx);
    assert_eq!(view.read_with(&visual, |view, _| view.overlay.target()), 0.);

    let area = visual.debug_bounds("mini-art-area").unwrap();
    visual.simulate_mouse_move(area.center(), None, Modifiers::default());
    draw(&mut visual);
    assert_eq!(view.read_with(&visual, |view, _| view.overlay.target()), 1.);

    click(&mut visual, "mini-shuffle");
    assert!(read(&fixture, &visual, |player| player.is_shuffled()));
    click(&mut visual, "mini-volume");
    let bar = visual.debug_bounds("mini-volume-bar").unwrap();
    assert!(bar.size.height > bar.size.width);

    visual.simulate_mouse_move(point(px(5.), px(5.)), None, Modifiers::default());
    draw(&mut visual);
}

#[gpui_kit::test]
fn dragging_the_progress_bar_shows_the_knob_and_seeks_when_released(cx: &mut TestAppContext) {
    let (fixture, mut visual) = open_mini(cx, &[1], (372., 300.));
    let bar = visual.debug_bounds("mini-progress-bar").unwrap();
    assert!(visual.debug_bounds("mini-progress-knob").is_none());
    let middle = point(bar.origin.x + bar.size.width * 0.5, bar.center().y);

    visual.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    draw(&mut visual);
    assert!(visual.debug_bounds("mini-progress-knob").is_some());
    fixture.player.update(&mut visual, |player, cx| {
        player.force_position(0., true, cx)
    });
    visual.simulate_mouse_up(middle, MouseButton::Left, Modifiers::default());
    draw(&mut visual);

    assert!(visual.debug_bounds("mini-progress-knob").is_none());
    let position = read(&fixture, &visual, |player| player.position_secs());
    assert!((position - 90.).abs() < 5., "{position}");
}

#[gpui_kit::test]
fn an_error_shown_before_the_window_opened_is_not_shown_again(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    cx.update(|cx| Toaster::show("Old error", ToastKind::Error, cx));
    fixture.mini.update(cx, |mini, cx| mini.open(cx));
    let mut visual = visual_of(&fixture, cx);

    visual.update(|_, cx| Toaster::show("Saved", ToastKind::Success, cx));
    draw(&mut visual);

    assert!(visual.debug_bounds("mini-error").is_none());
}

#[gpui_kit::test]
fn nothing_opaque_is_painted_in_the_shadow_padding(cx: &mut TestAppContext) {
    let (_fixture, mut visual) = open_mini(cx, &[1], (372., 196.));
    let (quads, scale) = visual.update(|window, _| (window.painted_quads(), window.scale_factor()));
    let body = visual.debug_bounds("mini-container").unwrap().scale(scale);

    let outside_bounds: Vec<_> = quads
        .iter()
        .filter(|quad| !quad.background.is_transparent())
        .filter(|quad| quad.bounds.intersect(&body) != quad.bounds)
        .map(|quad| quad.bounds)
        .collect();

    assert!(outside_bounds.is_empty(), "{outside_bounds:?}");
}

#[gpui_kit::test]
fn the_body_layers_are_square_like_the_web_app(cx: &mut TestAppContext) {
    let (_fixture, mut visual) = open_mini(cx, &[1], (372., 196.));
    let (quads, scale) = visual.update(|window, _| (window.painted_quads(), window.scale_factor()));
    let body = visual.debug_bounds("mini-container").unwrap().scale(scale);

    let radii: Vec<_> = quads
        .iter()
        .filter(|quad| quad.bounds == body)
        .map(|quad| quad.corner_radii.top_left.0)
        .collect();

    assert!(!radii.is_empty() && radii.iter().all(|radius| *radius == 0.));
}

#[gpui_kit::test]
fn a_polled_position_reaches_the_progress_bar(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let progress = view_of(&fixture, cx).read_with(cx, |view, _| view.progress.clone());

    let count = count_notifications(&progress, cx, |cx| {
        fixture
            .player
            .update(cx, |player, cx| player.apply_polled_position(2., cx));
    });

    assert_eq!(count, 1);
}
