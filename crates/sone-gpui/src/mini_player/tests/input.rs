use gpui_kit::{point, px, Modifiers, TestAppContext};

use super::{current_id, open_fixture, toggle, view_of, visual_of, window_count};
use crate::collection::test_support::wait_until;
use crate::now_playing::test_support::draw;

#[gpui_kit::test]
fn escape_and_the_close_button_close_the_window_and_the_open_state(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let handle = fixture.mini.read_with(cx, |mini, _| mini.handle.unwrap());
    let mut visual = gpui_kit::VisualTestContext::from_window(handle, cx);
    visual.simulate_keystrokes("escape");
    visual.run_until_parked();

    assert_eq!(window_count(cx), 0);
    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
}

#[gpui_kit::test]
fn the_pointer_over_the_window_brings_the_handle_and_the_buttons_up_and_leaving_hides_them(
    cx: &mut TestAppContext,
) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);
    let view = view_of(&fixture, cx);
    let mut visual = visual_of(&fixture, cx);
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
    let mut visual = visual_of(&fixture, cx);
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
