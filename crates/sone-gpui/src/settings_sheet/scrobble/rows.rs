use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::menu::render_spinner;
use crate::settings_sheet::controls::DISABLED_OPACITY;

const GLYPH_SIZE: f32 = 38.;
const ACCENT_TINT_ALPHA: f32 = 0.1;
const ACCENT_TINT_END: f32 = 0.72;

pub(super) fn render_row_frame(is_connected: bool, theme: &DerivedTheme) -> Div {
    div()
        .relative()
        .px_4()
        .py(px(14.))
        .when(is_connected, |this| {
            this.bg(linear_gradient(
                90.,
                linear_color_stop(theme.accent.alpha(ACCENT_TINT_ALPHA), 0.),
                linear_color_stop(theme.accent.alpha(0.), ACCENT_TINT_END),
            ))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(2.))
                    .bg(theme.accent),
            )
        })
}

pub(super) fn render_identity(
    glyph: &'static str,
    name: &'static str,
    status: impl IntoElement,
    theme: &DerivedTheme,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .size(px(GLYPH_SIZE))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded_xl()
                .bg(theme.bg_surface)
                .border_1()
                .border_color(theme.border_subtle)
                .child(svg().path(glyph).size(px(20.)).text_color(theme.accent)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(TypeRole::TitleMedium.emphasized_weight())
                        .text_color(theme.text_primary)
                        .child(name),
                )
                .child(div().mt(px(2.)).text_size(px(11.5)).child(status)),
        )
}

pub(super) fn render_connected_status(username: &str, theme: &DerivedTheme) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_color(theme.text_secondary)
        .child(
            div()
                .size(px(7.))
                .flex_shrink_0()
                .rounded_full()
                .bg(theme.accent),
        )
        .child("Scrobbling as")
        .child(
            div()
                .font_weight(TypeRole::TitleMedium.weight())
                .text_color(theme.text_primary)
                .child(username.to_string()),
        )
}

pub(super) fn render_muted(text: &'static str, theme: &DerivedTheme) -> Div {
    div().text_color(theme.text_muted).child(text)
}

pub(super) fn render_error_line(error: &str, theme: &DerivedTheme) -> Div {
    div()
        .debug_selector(|| "scrobble-error".into())
        .mt_2()
        .text_size(px(11.5))
        .text_color(theme.error)
        .child(error.to_string())
}

pub(super) fn render_hint(text: &'static str, theme: &DerivedTheme) -> Div {
    div()
        .text_size(px(11.5))
        .text_color(theme.text_muted)
        .child(text)
}

pub(super) fn render_pill_button(
    id: &'static str,
    label: &'static str,
    is_enabled: bool,
    is_busy: bool,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let hover_bg = theme.accent_hover;
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .items_center()
        .gap(px(6.))
        .px_4()
        .py(px(6.))
        .rounded_full()
        .bg(theme.accent)
        .text_size(px(13.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .text_color(theme.on_accent)
        .map(|this| match is_enabled {
            true => this.cursor_pointer().hover(move |style| style.bg(hover_bg)),
            false => this.opacity(DISABLED_OPACITY),
        })
        .when(is_busy, |this| {
            this.child(render_spinner("pill-busy", 13., theme))
        })
        .child(label)
}

pub(super) fn render_disconnect_button(id: &'static str, theme: &DerivedTheme) -> Stateful<Div> {
    let hover_color = theme.error;
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex_shrink_0()
        .cursor_pointer()
        .text_size(px(11.5))
        .text_color(theme.text_muted)
        .hover(move |style| style.text_color(hover_color))
        .child("Disconnect")
}
