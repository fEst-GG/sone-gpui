use gpui_kit::*;

use crate::appearance::{has_overflow, render_scrollbar, DerivedTheme, TypeRole, SCROLLBAR_WIDTH};
use crate::smooth_scroll::SmoothScroll;

pub fn measure_gutter(handle: &ScrollHandle) -> f32 {
    match has_overflow(handle) {
        true => SCROLLBAR_WIDTH,
        false => 0.,
    }
}

pub fn render_scroll_area(
    id: &'static str,
    handle: &ScrollHandle,
    smooth_scroll: &SmoothScroll,
    content: impl IntoElement,
    theme: &DerivedTheme,
) -> Div {
    let gutter = measure_gutter(handle);
    div()
        .relative()
        .size_full()
        .child(
            div()
                .id(id)
                .debug_selector(|| id.to_string())
                .size_full()
                .overflow_y_scroll()
                .track_scroll(handle)
                .pl_6()
                .pr(px(24. + gutter))
                .py_4()
                .child(content),
        )
        .child(smooth_scroll.render_listener())
        .child(render_scrollbar(handle, theme))
}

pub fn render_empty_state(icon: &'static str, message: &'static str, theme: &DerivedTheme) -> Div {
    div()
        .debug_selector(|| "drawer-empty".to_string())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .py_16()
        .child(
            div().mb_3().child(
                svg()
                    .path(icon)
                    .size(px(40.))
                    .text_color(theme.text_disabled),
            ),
        )
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(21.))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_disabled)
                .child(message),
        )
}
