use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::DerivedTheme;

pub(super) fn render_round_button(
    id: &'static str,
    icon: &'static str,
    icon_size: f32,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let hover_bg = theme.border_subtle;
    div()
        .id(id)
        .debug_selector(|| id.to_string())
        .size(px(32.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .child(
            svg()
                .path(icon)
                .size(px(icon_size))
                .text_color(theme.text_secondary),
        )
}

pub(super) fn render_mode_button(
    id: &'static str,
    icon: &'static str,
    is_active: bool,
    badge: Option<&'static str>,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let hover_bg = theme.border_subtle;
    let hover_color = theme.text_primary;
    let color = if is_active {
        theme.accent
    } else {
        theme.text_secondary
    };
    div()
        .id(id)
        .debug_selector(|| id.to_string())
        .group(id)
        .relative()
        .size(px(32.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(!is_active, |this| {
            this.hover(move |style| style.bg(hover_bg))
        })
        .child(
            svg()
                .path(icon)
                .size(px(15.))
                .text_color(color)
                .when(!is_active, |this| {
                    this.group_hover(id, move |style| style.text_color(hover_color))
                }),
        )
        .when_some(badge, |this, badge| {
            this.child(
                div()
                    .absolute()
                    .top(px(-2.))
                    .right(px(-2.))
                    .size(px(12.))
                    .rounded_full()
                    .bg(theme.accent)
                    .text_color(theme.on_accent)
                    .text_size(px(7.))
                    .font_weight(FontWeight::BOLD)
                    .line_height(relative(1.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(badge),
            )
        })
        .when(is_active, |this| {
            this.child(
                div()
                    .absolute()
                    .bottom(px(-2.))
                    .left(relative(0.5))
                    .ml(px(-2.))
                    .size(px(4.))
                    .rounded_full()
                    .bg(theme.accent),
            )
        })
}
