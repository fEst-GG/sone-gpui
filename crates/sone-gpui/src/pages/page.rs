use std::time::Duration;

use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole, SCROLLBAR_WIDTH};
use crate::motion::SKELETON_MAX_FPS;

pub const PAGE_MAX_WIDTH: f32 = 1520.;

pub fn render_page_root(theme: &DerivedTheme) -> Div {
    div().w_full().min_h_full().bg(linear_gradient(
        180.,
        linear_color_stop(theme.bg_surface, 0.),
        linear_color_stop(theme.bg_base, 1.),
    ))
}

pub fn render_list_backdrop(
    theme: &DerivedTheme,
    scroll_offset: Pixels,
    content_height: Pixels,
) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .bottom_0()
        .right(px(SCROLLBAR_WIDTH))
        .overflow_hidden()
        .child(
            div()
                .debug_selector(|| "list-backdrop".to_string())
                .absolute()
                .left_0()
                .right_0()
                .top(scroll_offset)
                .h(content_height)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(theme.bg_surface, 0.),
                    linear_color_stop(theme.bg_base, 1.),
                )),
        )
}

pub fn render_page_container() -> Div {
    div().mx_auto().w_full().max_w(px(PAGE_MAX_WIDTH))
}

pub fn animate_pulse<E: Styled + IntoElement + 'static>(element: E) -> AnyElement {
    element
        .with_animation(
            "pulse",
            Animation::new(Duration::from_secs(2))
                .repeat()
                .with_max_fps(SKELETON_MAX_FPS),
            |this, delta| {
                let phase = (delta * std::f32::consts::TAU).cos() * 0.5 + 0.5;
                this.opacity(0.5 + 0.5 * phase)
            },
        )
        .into_any_element()
}

pub fn render_skeleton_bar(width: DefiniteLength, height: f32, color: Rgba) -> AnyElement {
    animate_pulse(div().w(width).h(px(height)).rounded(px(4.)).bg(color))
}

pub fn render_error(theme: &DerivedTheme, title: &str, message: &str) -> Div {
    div()
        .py_12()
        .text_center()
        .child(
            div()
                .text_size(px(14.))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_muted)
                .child(title.to_string()),
        )
        .child(
            div()
                .mt_1()
                .text_size(px(12.))
                .font_weight(TypeRole::BodySmall.weight())
                .text_color(theme.text_faint)
                .child(message.to_string()),
        )
}

pub fn render_empty(theme: &DerivedTheme, message: &str) -> Div {
    div().py_12().text_center().child(
        div()
            .text_size(px(14.))
            .font_weight(TypeRole::BodyMedium.weight())
            .text_color(theme.text_muted)
            .child(message.to_string()),
    )
}

pub fn render_titled_empty(
    icon: Option<&'static str>,
    title: &str,
    hint: &str,
    theme: &DerivedTheme,
) -> Div {
    div()
        .py_16()
        .flex()
        .flex_col()
        .items_center()
        .text_center()
        .children(icon.map(|icon| {
            svg()
                .path(icon)
                .size(px(48.))
                .mb_4()
                .text_color(theme.text_disabled)
        }))
        .child(
            div()
                .mb_2()
                .text_size(px(18.))
                .line_height(px(28.))
                .font_weight(TypeRole::TitleMedium.emphasized_weight())
                .text_color(theme.text_primary)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(theme.text_muted)
                .child(hint.to_string()),
        )
}
