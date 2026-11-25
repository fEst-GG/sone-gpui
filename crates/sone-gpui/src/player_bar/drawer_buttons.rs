use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::now_playing::{Drawer, DrawerTab};

pub(super) fn render_drawer_button(
    tab: DrawerTab,
    tooltip: &'static str,
    theme: &DerivedTheme,
    cx: &App,
) -> Stateful<Div> {
    let drawer = Drawer::global(cx);
    let is_active = {
        let drawer = drawer.read(cx);
        drawer.is_open() && drawer.tab() == tab
    };
    let id = SharedString::from(format!("drawer-button-{}", tab.label()));
    let selector = format!("{id}-{}", if is_active { "active" } else { "idle" });
    let hover_text = theme.text_primary;
    let color = if is_active {
        theme.accent
    } else {
        theme.text_faint
    };
    div()
        .id(id.clone())
        .debug_selector(|| selector)
        .group(id.clone())
        .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
        .on_click(move |_, _, cx| {
            drawer.update(cx, |drawer, cx| drawer.toggle_tab(tab, cx));
        })
        .child(
            svg()
                .path(tab.icon())
                .size(px(16.))
                .text_color(color)
                .when(!is_active, |this| {
                    this.group_hover(id, move |style| style.text_color(hover_text))
                }),
        )
}
