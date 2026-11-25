use gpui_kit::base::Root;
use gpui_kit::{
    point, px, size, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext,
    VisualTestContext,
};

use super::ShortcutsModal;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::collection::test_support::open_library;
use crate::shortcuts::{ActionId, Bindings, KeyCombo, Shortcuts};

fn open_modal(cx: &mut TestAppContext) -> (Entity<ShortcutsModal>, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let modal = cx.update(|cx| ShortcutsModal::global(cx));
    modal.update(cx, |modal, cx| modal.open(cx));
    let view = modal.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(size(px(1200.), px(900.)));
    draw(cx);
    (modal, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn click_at(cx: &mut VisualTestContext, selector: &'static str, click_count: usize) {
    let position = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count,
        modifiers: Modifiers::default(),
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        position,
        button: MouseButton::Left,
        click_count,
        modifiers: Modifiers::default(),
    });
    draw(cx);
}

fn press(cx: &mut VisualTestContext, keystroke: &'static str) {
    cx.simulate_keystrokes(keystroke);
    draw(cx);
}

fn read_combo(cx: &mut VisualTestContext, action: ActionId) -> Option<KeyCombo> {
    cx.update(|_, cx| {
        Shortcuts::global(cx)
            .read(cx)
            .bindings()
            .get(action)
            .cloned()
    })
}

fn read_stored(cx: &mut VisualTestContext) -> Bindings {
    let stored = cx.update(|_, cx| {
        AppState::global(cx)
            .collection
            .store()
            .preference("sone.shortcuts.v2")
            .unwrap()
    });
    Bindings::from_json(stored.as_ref())
}

fn read_edited_action(
    modal: &Entity<ShortcutsModal>,
    cx: &mut VisualTestContext,
) -> Option<ActionId> {
    modal.read_with(cx, |modal, _| modal.edited_action)
}

#[gpui_kit::test]
fn every_action_with_a_label_is_listed_but_not_the_navigation_keys(cx: &mut TestAppContext) {
    let (_, cx) = open_modal(cx);

    assert!(cx.debug_bounds("shortcut-row-PlayPause").is_some());
    assert!(cx.debug_bounds("shortcut-row-QuitApp").is_some());
    assert!(cx.debug_bounds("shortcut-row-NavigateBack").is_none());
}

#[gpui_kit::test]
fn a_double_click_starts_capturing_and_a_single_click_does_not(cx: &mut TestAppContext) {
    let (modal, cx) = open_modal(cx);

    click_at(cx, "shortcut-row-ToggleMute", 1);
    assert_eq!(read_edited_action(&modal, cx), None);

    click_at(cx, "shortcut-row-ToggleMute", 2);
    assert_eq!(read_edited_action(&modal, cx), Some(ActionId::ToggleMute));
}

#[gpui_kit::test]
fn a_fixed_row_cannot_be_edited(cx: &mut TestAppContext) {
    let (modal, cx) = open_modal(cx);

    click_at(cx, "shortcut-row-RefreshData", 2);

    assert_eq!(read_edited_action(&modal, cx), None);
}

#[gpui_kit::test]
fn the_next_key_becomes_the_binding_and_is_stored(cx: &mut TestAppContext) {
    let (modal, cx) = open_modal(cx);
    click_at(cx, "shortcut-row-ToggleMute", 2);

    press(cx, "n");

    assert_eq!(
        read_combo(cx, ActionId::ToggleMute),
        Some(KeyCombo::plain("KeyN"))
    );
    assert_eq!(read_edited_action(&modal, cx), None);
    assert_eq!(
        read_stored(cx).get(ActionId::ToggleMute),
        Some(&KeyCombo::plain("KeyN"))
    );
}

#[gpui_kit::test]
fn a_combo_another_action_holds_moves_to_the_new_action(cx: &mut TestAppContext) {
    let (_, cx) = open_modal(cx);
    click_at(cx, "shortcut-row-NextTrack", 2);

    press(cx, "l");

    assert_eq!(
        read_combo(cx, ActionId::NextTrack),
        Some(KeyCombo::plain("KeyL"))
    );
    assert_eq!(read_combo(cx, ActionId::ToggleLike), None);
}

#[gpui_kit::test]
fn a_reserved_combo_is_refused_and_capturing_goes_on(cx: &mut TestAppContext) {
    let (modal, cx) = open_modal(cx);
    click_at(cx, "shortcut-row-ToggleMute", 2);

    press(cx, "ctrl-r");

    assert_eq!(read_edited_action(&modal, cx), Some(ActionId::ToggleMute));
    assert!(modal.read_with(cx, |modal, _| modal.has_reserved_hint));
    assert_eq!(
        read_combo(cx, ActionId::ToggleMute),
        Some(KeyCombo::plain("KeyM"))
    );

    press(cx, "n");
    assert_eq!(
        read_combo(cx, ActionId::ToggleMute),
        Some(KeyCombo::plain("KeyN"))
    );
    assert!(!modal.read_with(cx, |modal, _| modal.has_reserved_hint));
}

#[gpui_kit::test]
fn escape_cancels_capturing_first_and_closes_the_modal_second(cx: &mut TestAppContext) {
    let (modal, cx) = open_modal(cx);
    click_at(cx, "shortcut-row-ToggleMute", 2);

    press(cx, "escape");
    assert_eq!(read_edited_action(&modal, cx), None);
    assert!(modal.read_with(cx, |modal, _| modal.is_open()));
    assert_eq!(
        read_combo(cx, ActionId::ToggleMute),
        Some(KeyCombo::plain("KeyM"))
    );

    press(cx, "escape");
    assert!(!modal.read_with(cx, |modal, _| modal.is_open()));
}

#[gpui_kit::test]
fn restore_defaults_brings_back_every_binding(cx: &mut TestAppContext) {
    let (_, cx) = open_modal(cx);
    click_at(cx, "shortcut-row-ToggleMute", 2);
    press(cx, "n");

    click_at(cx, "shortcuts-restore", 1);

    assert_eq!(read_stored(cx), Bindings::default());
    assert_eq!(
        read_combo(cx, ActionId::ToggleMute),
        Some(KeyCombo::plain("KeyM"))
    );
}

#[gpui_kit::test]
fn the_backdrop_and_the_close_button_close_the_modal_but_the_card_does_not(
    cx: &mut TestAppContext,
) {
    let (modal, cx) = open_modal(cx);

    click_at(cx, "shortcuts-card", 1);
    assert!(modal.read_with(cx, |modal, _| modal.is_open()));

    click_at(cx, "shortcuts-close", 1);
    assert!(!modal.read_with(cx, |modal, _| modal.is_open()));

    modal.update(cx, |modal, cx| modal.open(cx));
    draw(cx);
    cx.simulate_click(point(px(10.), px(10.)), Modifiers::default());
    assert!(!modal.read_with(cx, |modal, _| modal.is_open()));
}
