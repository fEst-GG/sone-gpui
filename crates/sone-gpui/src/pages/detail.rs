use gpui_kit::*;

use super::page::render_page_root;
use crate::appearance::{cover_glow, render_tracked_text, DerivedTheme, TypeRole};
use crate::navigation::{AppView, ViewSelected};

pub fn render_load_failure<V: EventEmitter<ViewSelected> + 'static>(
    icon: &'static str,
    title: &str,
    message: &str,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
) -> Div {
    render_page_root(theme)
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_4()
                .px_8()
                .text_center()
                .child(
                    svg()
                        .path(icon)
                        .size(px(48.))
                        .text_color(theme.text_disabled),
                )
                .child(
                    div()
                        .text_size(px(18.))
                        .line_height(px(28.))
                        .font_weight(TypeRole::TitleMedium.emphasized_weight())
                        .text_color(theme.text_primary)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .max_w(px(448.))
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(theme.text_muted)
                        .child(message.to_string()),
                )
                .child(render_go_back(theme, cx)),
        )
}

pub fn render_go_back<V: EventEmitter<ViewSelected> + 'static>(
    theme: &DerivedTheme,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    div()
        .id("go-back")
        .debug_selector(|| "go-back".into())
        .mt_2()
        .px_6()
        .py_2()
        .rounded_full()
        .bg(theme.text_primary)
        .text_color(theme.bg_base)
        .text_size(px(14.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .cursor_pointer()
        .child("Go back")
        .on_click(cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Home))))
}

pub fn render_cover_box(content: AnyElement, theme: &DerivedTheme) -> Div {
    div()
        .size(px(232.))
        .flex_shrink_0()
        .rounded_lg()
        .overflow_hidden()
        .bg(theme.bg_surface_hover)
        .shadow(cover_glow())
        .child(content)
}

pub fn render_detail_title(kicker: &str, title: String, theme: &DerivedTheme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .pb_1()
        .min_w_0()
        .child(
            div()
                .text_size(px(12.))
                .font_weight(TypeRole::LabelMedium.emphasized_weight())
                .text_color(theme.text_secondary)
                .child(render_tracked_text(&kicker.to_uppercase(), 12., 0.1)),
        )
        .child(
            div()
                .text_size(px(42.))
                .line_height(px(52.5))
                .font_weight(TypeRole::DisplayMedium.emphasized_weight())
                .text_color(theme.text_primary)
                .text_ellipsis()
                .line_clamp(2)
                .child(title),
        )
}

pub fn render_detail_row(cover: Div, text: Div) -> Div {
    div()
        .px_8()
        .pb_8()
        .pt_8()
        .flex()
        .items_end()
        .gap(px(28.))
        .relative()
        .child(cover)
        .child(text)
}
