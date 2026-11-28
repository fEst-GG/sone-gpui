use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::signal_path::MONO;

#[derive(Clone, Copy, PartialEq)]
pub enum BannerTone {
    Idle,
    Active,
    Error,
}

pub fn render_status_banner(
    (banner_id, message_id): (&'static str, &'static str),
    address: String,
    message: &'static str,
    tone: BannerTone,
    theme: &DerivedTheme,
) -> Div {
    let (text, dot, surface, border) = match tone {
        BannerTone::Idle => (
            theme.text_muted,
            theme.text_faint,
            theme.bg_inset,
            theme.border_subtle,
        ),
        BannerTone::Active => (
            theme.accent,
            theme.accent,
            theme.accent.alpha(0.1),
            theme.accent.alpha(0.2),
        ),
        BannerTone::Error => (
            theme.error,
            theme.error,
            theme.error.alpha(0.1),
            theme.error.alpha(0.25),
        ),
    };
    div()
        .debug_selector(move || banner_id.into())
        .flex()
        .items_center()
        .gap(px(10.))
        .mb_4()
        .px(px(13.))
        .py(px(11.))
        .rounded(px(11.))
        .border_1()
        .border_color(border)
        .bg(surface)
        .child(div().size(px(8.)).flex_shrink_0().rounded_full().bg(dot))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .font_family(MONO)
                .text_size(px(12.))
                .text_color(theme.text_secondary)
                .child(address),
        )
        .child(
            div()
                .debug_selector(move || message_id.into())
                .ml_auto()
                .flex_shrink_0()
                .text_size(px(11.))
                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                .text_color(text)
                .child(message),
        )
}
