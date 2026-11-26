use gpui_kit::*;

use crate::appearance::{render_scrollbar, DerivedTheme, ScrollGutter};
use crate::empty_state::{EmptySize, EmptyState};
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

pub fn render_empty_state(icon: &'static str, message: &'static str) -> EmptyState {
    EmptyState::new(message)
        .size(EmptySize::Compact)
        .icon(icon)
        .selector("drawer-empty")
}
