mod artwork;
mod layout;
mod visibility;

use gpui_kit::{px, size, Modifiers, VisualTestContext};

use super::test_support::{advance_and_draw, draw};
use super::Drawer;
use crate::collection::test_support::wait_until;
use crate::window_layout::AdaptiveLayout;

pub(super) const QUEUE_BUTTON: [&str; 2] = [
    "drawer-button-Play queue-active",
    "drawer-button-Play queue-idle",
];
pub(super) const LYRICS_BUTTON: [&str; 2] =
    ["drawer-button-Lyrics-active", "drawer-button-Lyrics-idle"];

pub(super) fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

pub(super) fn click_button(cx: &mut VisualTestContext, button: [&'static str; 2]) {
    let selector = button
        .into_iter()
        .find(|selector| cx.debug_bounds(selector).is_some())
        .expect("no drawer button");
    click(cx, selector);
}

pub(super) fn is_button_active(cx: &mut VisualTestContext, button: [&'static str; 2]) -> bool {
    cx.debug_bounds(button[0]).is_some()
}

pub(super) fn settle(cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        let Some(root) = cx.debug_bounds("now-playing-drawer") else {
            return true;
        };
        cx.debug_bounds("drawer-panel")
            .is_none_or(|panel| panel.origin.y - root.origin.y <= px(0.5))
    });
}

pub(super) fn open_drawer(cx: &mut VisualTestContext) {
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    settle(cx);
}

pub(super) fn press(cx: &mut VisualTestContext, keystroke: &str) {
    cx.simulate_keystrokes(keystroke);
    draw(cx);
}

pub(super) fn apply_window_size(cx: &mut VisualTestContext, width: f32, height: f32) {
    let viewport = size(px(width), px(height));
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
    });
    cx.simulate_resize(viewport);
    crate::animation::settle_frames(cx);
}
