use gpui_kit::*;

use crate::appearance::{render_scrollbar, DerivedTheme, ScrollGutter, TypeRole};
use crate::smooth_scroll::SmoothScroll;

pub fn render_scroll_area(
    id: &'static str,
    handle: &ScrollHandle,
    smooth_scroll: &SmoothScroll,
    gutter: &ScrollGutter,
    content: impl IntoElement,
    theme: &DerivedTheme,
) -> Div {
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
                .pr(px(24. + gutter.width()))
                .py_4()
                .child(content),
        )
        .child(gutter.probe(handle))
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
