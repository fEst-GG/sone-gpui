use gpui_kit::{px, size, TestAppContext};

use super::tests::open_layout;
use crate::header::MenuEntry;
use crate::now_playing::Drawer;

#[gpui_kit::test]
fn the_settings_entry_opens_the_sheet_and_escape_closes_it(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    assert!(cx.debug_bounds("settings-sheet").is_none());

    layout.update(cx, |layout, cx| {
        layout.open_entry_view(MenuEntry::Settings, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("settings-sheet").is_some());
    assert_eq!(layout.read_with(cx, |layout, _| layout.open_entry), None);

    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("settings-sheet").is_none());
}

#[gpui_kit::test]
fn the_other_menu_entries_keep_the_placeholder_card(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);

    layout.update(cx, |layout, cx| {
        layout.open_entry_view(MenuEntry::About, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("settings-sheet").is_none());
    assert_eq!(
        layout.read_with(cx, |layout, _| layout.open_entry),
        Some(MenuEntry::About)
    );
}

#[gpui_kit::test]
fn escape_closes_the_sheet_before_the_drawer_and_fullscreen(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    cx.update(|window, _| window.toggle_fullscreen());
    layout.update(cx, |layout, cx| {
        layout.open_entry_view(MenuEntry::Settings, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("settings-sheet").is_none());
    assert!(cx.update(|_, cx| Drawer::global(cx).read(cx).is_open()));
    assert!(cx.update(|window, _| window.is_fullscreen()));

    cx.simulate_keystrokes("escape");
    assert!(!cx.update(|_, cx| Drawer::global(cx).read(cx).is_open()));
    assert!(cx.update(|window, _| window.is_fullscreen()));
}

#[gpui_kit::test]
fn the_sheet_sits_above_the_drawer(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    layout.update(cx, |layout, cx| {
        layout.open_entry_view(MenuEntry::Settings, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let close = cx.debug_bounds("settings-close").unwrap().center();
    cx.simulate_click(close, Default::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("settings-sheet").is_none());
    assert!(cx.update(|_, cx| Drawer::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn escape_with_the_focus_behind_the_sheet_still_closes_only_the_sheet(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    layout.update(cx, |layout, cx| {
        layout.open_entry_view(MenuEntry::Settings, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let layout_focus = layout.read_with(cx, |layout, _| layout.focus_handle.clone());
    cx.update(|window, cx| window.focus(&layout_focus, cx));

    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("settings-sheet").is_none());
    assert!(cx.update(|_, cx| Drawer::global(cx).read(cx).is_open()));
}
