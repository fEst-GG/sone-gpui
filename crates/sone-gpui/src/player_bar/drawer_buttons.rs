use gpui_kit::*;

use crate::icon_button::IconButton;
use crate::now_playing::{Drawer, DrawerTab};

pub(super) fn is_tab_active(tab: DrawerTab, cx: &App) -> bool {
    let drawer = Drawer::global(cx).read(cx);
    drawer.is_open() && drawer.tab(cx) == tab
}

pub(super) fn toggle_tab(tab: DrawerTab, cx: &mut App) {
    Drawer::global(cx).update(cx, |drawer, cx| drawer.toggle_tab(tab, cx));
}

pub(super) fn render_drawer_button(tab: DrawerTab, tooltip: &'static str, cx: &App) -> IconButton {
    let is_active = is_tab_active(tab, cx);
    let id = format!("drawer-button-{}", tab.label());
    let state = if is_active { "active" } else { "idle" };
    IconButton::new(SharedString::from(id.clone()), tab.icon())
        .selector(format!("{id}-{state}"))
        .with_active(is_active)
        .tooltip(tooltip)
        .on_click(move |_, _, cx| toggle_tab(tab, cx))
}
