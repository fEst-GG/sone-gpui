use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::base::slider::SliderEvent;
use gpui_kit::base::Root;
use gpui_kit::{
    div, point, px, size, AppContext, Context, Entity, IntoElement, Modifiers, MouseButton,
    ParentElement, Render, ScrollDelta, ScrollEvent, Styled, TestAppContext, VisualTestContext,
    Window,
};

use super::PlayerBar;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::playback::Player;

const POINTER_FRACTIONS: [f32; 4] = [0.1, 0.25, 0.75, 0.9];

struct Harness {
    player_bar: Entity<PlayerBar>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_end()
            .child(self.player_bar.clone())
    }
}

fn open_player_bar(
    cx: &mut TestAppContext,
) -> (Entity<Player>, Entity<PlayerBar>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(AppState::for_tests());
    });
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let player_bar = cx.new(|cx| PlayerBar::new(player.clone(), cx));
    let harness = cx.new(|_| Harness {
        player_bar: player_bar.clone(),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1270.), px(400.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (player, player_bar, cx)
}

fn click_at_fraction(cx: &mut VisualTestContext, selector: &'static str, fraction: f32) {
    let bar = cx.debug_bounds(selector).unwrap();
    let x = bar.origin.x + bar.size.width * fraction;
    cx.simulate_click(point(x, bar.center().y), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn the_volume_under_the_pointer_is_its_fraction_of_the_bar(cx: &mut TestAppContext) {
    let (player, _, cx) = open_player_bar(cx);
    for fraction in POINTER_FRACTIONS {
        click_at_fraction(cx, "volume-bar", fraction);
        let volume = player.read_with(cx, |player, _| player.volume());
        assert!(
            (volume - fraction).abs() <= 0.01,
            "clicked at {fraction} of the bar, volume became {volume}"
        );
    }
}

#[gpui_kit::test]
fn the_seek_position_under_the_pointer_is_its_fraction_of_the_bar(cx: &mut TestAppContext) {
    let (_, player_bar, cx) = open_player_bar(cx);
    let released_ratios = Rc::new(RefCell::new(Vec::new()));
    let seek_slider = player_bar.read_with(cx, |player_bar, _| player_bar.seek_slider.clone());
    let _subscription = cx.update(|_, cx| {
        let released_ratios = released_ratios.clone();
        cx.subscribe(&seek_slider, move |_, event: &SliderEvent, _| {
            if let SliderEvent::Release(value) = event {
                released_ratios.borrow_mut().push(value.end());
            }
        })
    });
    for fraction in POINTER_FRACTIONS {
        click_at_fraction(cx, "seek-bar", fraction);
    }
    let released_ratios = released_ratios.borrow();
    assert_eq!(released_ratios.len(), POINTER_FRACTIONS.len());
    for (ratio, fraction) in released_ratios.iter().zip(POINTER_FRACTIONS) {
        assert!(
            (ratio - fraction).abs() <= 0.01,
            "clicked at {fraction} of the bar, the seek ratio became {ratio}"
        );
    }
}

#[gpui_kit::test]
fn the_volume_knob_stays_visible_while_dragging_outside_the_slider(cx: &mut TestAppContext) {
    let (_, _, cx) = open_player_bar(cx);
    let bar = cx.debug_bounds("volume-bar").unwrap();
    let start_point = point(bar.origin.x + bar.size.width * 0.5, bar.center().y);
    let outside_point = point(bar.origin.x - px(300.), bar.origin.y - px(200.));

    cx.simulate_mouse_move(start_point, None, Modifiers::default());
    cx.simulate_mouse_down(start_point, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(outside_point, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("volume-knob").is_some());

    cx.simulate_mouse_up(outside_point, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("volume-knob").is_none());
}

#[gpui_kit::test]
fn the_volume_knob_stays_visible_when_a_drag_is_released_over_the_bar(cx: &mut TestAppContext) {
    let (_, _, cx) = open_player_bar(cx);
    let bar = cx.debug_bounds("volume-bar").unwrap();
    let on_bar = point(bar.origin.x + bar.size.width * 0.5, bar.center().y);
    let outside = point(bar.origin.x - px(300.), bar.origin.y - px(200.));

    cx.simulate_mouse_move(on_bar, None, Modifiers::default());
    cx.simulate_mouse_down(on_bar, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(on_bar, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(on_bar, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("volume-knob").is_some());
}

#[gpui_kit::test]
fn the_slider_value_follows_the_player_volume(cx: &mut TestAppContext) {
    let (player, player_bar, cx) = open_player_bar(cx);
    player.update(cx, |player, cx| player.set_volume(0.3, cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let slider = player_bar.read_with(cx, |player_bar, cx| {
        player_bar.volume_slider.read(cx).slider_value(cx)
    });
    assert!((slider - 0.3).abs() < 0.001);
}

#[gpui_kit::test]
fn a_wheel_change_during_a_drag_survives_the_release(cx: &mut TestAppContext) {
    let (player, _, cx) = open_player_bar(cx);
    let bar = cx.debug_bounds("volume-bar").unwrap();
    let on_bar = point(bar.origin.x + bar.size.width * 0.5, bar.center().y);
    let outside = point(bar.origin.x - px(300.), bar.origin.y - px(200.));

    cx.simulate_mouse_move(on_bar, None, Modifiers::default());
    cx.simulate_mouse_down(on_bar, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(on_bar, MouseButton::Left, Modifiers::default());
    let dragged = player.read_with(cx, |player, _| player.volume());
    cx.simulate_event(ScrollEvent {
        position: on_bar,
        delta: ScrollDelta::Pixels(point(px(0.), px(10.))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let scrolled = player.read_with(cx, |player, _| player.volume());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert_ne!(scrolled, dragged);
    assert_eq!(player.read_with(cx, |player, _| player.volume()), scrolled);
}
