use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::DerivedTheme;

fn tooltip_for(is_open: bool) -> &'static str {
    match is_open {
        true => "Close miniplayer",
        false => "Open miniplayer",
    }
}

pub(super) fn render_mini_player_button(is_open: bool, theme: &DerivedTheme) -> Stateful<Div> {
    let tooltip = tooltip_for(is_open);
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
            div()
                .debug_selector(|| format!("mini-player-icon-{is_open}"))
                .child(
                    svg()
                        .path("icons/picture-in-picture-2.svg")
                        .size(px(16.))
                        .text_color(color)
                        .when(!is_open, |this| {
                            this.group_hover("mini-player", move |style| {
                                style.text_color(hover_text)
                            })
                        }),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::tooltip_for;

    #[test]
    fn the_tooltip_names_the_action_of_the_next_click() {
        assert_eq!(tooltip_for(false), "Open miniplayer");
        assert_eq!(tooltip_for(true), "Close miniplayer");
    }
}
