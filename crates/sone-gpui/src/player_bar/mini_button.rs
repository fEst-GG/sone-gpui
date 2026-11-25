use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::DerivedTheme;

pub(super) fn render_mini_player_button(is_open: bool, theme: &DerivedTheme) -> Stateful<Div> {
    let tooltip = match is_open {
        true => "Close miniplayer",
        false => "Open miniplayer",
    };
    let hover_text = theme.text_primary;
    let color = match is_open {
        true => theme.accent,
        false => theme.text_faint,
    };
    div()
        .id("mini-player")
        .debug_selector(|| "mini-player".to_string())
        .group("mini-player")
        .cursor_pointer()
        .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
        .child(
            svg()
                .path("icons/picture-in-picture-2.svg")
                .size(px(16.))
                .text_color(color)
                .when(!is_open, |this| {
                    this.group_hover("mini-player", move |style| style.text_color(hover_text))
                }),
        )
}
