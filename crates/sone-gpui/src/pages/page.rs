use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, SCROLLBAR_WIDTH};
use crate::motion::SKELETON_MAX_FPS;
use crate::window_layout::AdaptiveLayout;

pub const PAGE_MAX_WIDTH: f32 = 1520.;
const PAGE_SIDE_PADDING: f32 = 32.;
const MOBILE_PAGE_SIDE_PADDING: f32 = 16.;

pub fn mobile_row_inset(cx: &App) -> Pixels {
    match AdaptiveLayout::uses_mobile_shell(cx) {
        true => px(MOBILE_PAGE_SIDE_PADDING),
        false => px(0.),
    }
}

pub fn page_side_padding(cx: &App) -> Pixels {
    match AdaptiveLayout::uses_mobile_shell(cx) {
        true => px(MOBILE_PAGE_SIDE_PADDING),
        false => px(PAGE_SIDE_PADDING),
    }
}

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
            render_list_gradient(theme, scroll_offset, content_height)
                .debug_selector(|| "list-backdrop".to_string()),
        )
}

pub fn render_list_gradient(
    theme: &DerivedTheme,
    scroll_offset: Pixels,
    content_height: Pixels,
) -> Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .top(scroll_offset)
        .h(content_height)
        .bg(linear_gradient(
            180.,
            linear_color_stop(theme.bg_surface, 0.),
            linear_color_stop(theme.bg_base, 1.),
        ))
}

pub fn render_titled_page(
    root: Div,
    container: Div,
    header: impl IntoElement,
    body: impl IntoElement,
    is_failed: bool,
) -> Div {
    root.when(is_failed, |this| this.h_full().flex().flex_col())
        .child(
            container
                .when(is_failed, |this| this.flex_1().flex().flex_col())
                .child(
                    div()
                        .when(is_failed, |this| this.flex_1().flex().flex_col())
                        .child(header)
                        .child(if is_failed {
                            div().flex_1().child(body).into_any_element()
                        } else {
                            body.into_any_element()
                        }),
                ),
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
