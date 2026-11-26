use gpui_kit::{point, px, Modifiers, TestAppContext};

use super::controls::open_mini;
use super::{
    current_id, open_fixture, read_window_title, toggle, view_of, visual_of, window_count,
};
use crate::collection::test_support::wait_until;
use crate::now_playing::test_support::draw;

#[gpui_kit::test]
fn escape_brings_the_main_layout_back(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let mut visual = visual_of(cx);
    visual.simulate_keystrokes("escape");
    visual.run_until_parked();

    assert_eq!(window_count(cx), 1);
    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
    assert_eq!(read_window_title(cx).as_deref(), Some("SONE"));
}

#[gpui_kit::test]
fn the_pointer_over_the_window_brings_the_handle_and_the_buttons_up_and_leaving_hides_them(
    cx: &mut TestAppContext,
) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let view = view_of(&fixture, cx);
    let mut visual = visual_of(cx);
    assert_eq!(view.read_with(&visual, |view, _| view.chrome.target()), 0.);

    let container = visual.debug_bounds("mini-container").unwrap();
    visual.simulate_mouse_move(container.center(), None, Modifiers::default());
    draw(&mut visual);
    assert_eq!(view.read_with(&visual, |view, _| view.chrome.target()), 1.);
    assert_eq!(view.read_with(&visual, |view, _| view.inset.target()), 1.);

    visual.simulate_mouse_move(point(px(1.), px(1.)), None, Modifiers::default());
    draw(&mut visual);
    assert_eq!(view.read_with(&visual, |view, _| view.chrome.target()), 0.);
}

#[gpui_kit::test]
fn space_right_and_left_drive_the_player_from_the_mini_window(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1, 2, 3]);
    toggle(&fixture, cx);
    let mut visual = visual_of(cx);
    wait_until(&mut visual, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.is_playing())
    });

    visual.simulate_keystrokes("space");
    visual.run_until_parked();
    assert!(!fixture
        .player
        .read_with(&visual, |player, _| player.is_playing()));

    visual.simulate_keystrokes("right");
    wait_until(&mut visual, |cx| current_id(&fixture, cx) == Some(2));
    assert_eq!(current_id(&fixture, &visual), Some(2));
}

#[gpui_kit::test]
fn the_pointer_moving_onto_a_chrome_control_keeps_the_chrome_up(cx: &mut TestAppContext) {
    for selector in ["mini-close", "mini-drag", "mini-grip"] {
        let (fixture, mut visual) = open_mini(cx, &[1], (372., 196.));
        let view = view_of(&fixture, cx);
        let container = visual.debug_bounds("mini-container").unwrap();
        visual.simulate_mouse_move(container.center(), None, Modifiers::default());
        draw(&mut visual);
        let control = visual.debug_bounds(selector).unwrap();
        visual.simulate_mouse_move(control.center(), None, Modifiers::default());
        draw(&mut visual);
        assert_eq!(
            view.read_with(&visual, |view, _| view.chrome.target()),
            1.,
            "{selector}"
        );
    }
}

#[gpui_kit::test]
fn the_close_button_sits_in_the_top_right_corner_of_the_body_in_every_tier(
    cx: &mut TestAppContext,
) {
    for (window, right) in [((372., 196.), 6.), ((348., 172.), 6.), ((348., 76.), 2.)] {
        let (_fixture, mut visual) = open_mini(cx, &[1], window);
        let container = visual.debug_bounds("mini-container").unwrap();
        let close = visual.debug_bounds("mini-close").unwrap();
        assert_eq!(close.top() - container.top(), px(4.));
        assert_eq!(container.right() - close.right(), px(right));
        assert_eq!(close.size, gpui_kit::size(px(20.), px(20.)));
    }
}
