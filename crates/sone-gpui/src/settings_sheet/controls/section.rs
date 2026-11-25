use gpui_kit::*;

use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};

pub fn render_section_header(text: &str, is_first: bool, theme: &DerivedTheme) -> Div {
    let spacing = match is_first {
        true => div().mb(px(10.)),
        false => div().mt_6().mb_1(),
    };
    spacing
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .text_color(theme.text_faint)
        .child(render_tracked_line(&text.to_uppercase(), 10.5, 0.1333))
}

pub fn render_description(text: &'static str, theme: &DerivedTheme) -> Div {
    div()
        .mt(px(10.))
        .text_size(px(11.))
        .font_weight(TypeRole::BodyMedium.weight())
        .text_color(theme.text_muted)
        .child(text)
}
