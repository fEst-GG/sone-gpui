use gpui_kit::*;

use super::page::render_page_root;
use crate::appearance::{cover_glow, DerivedTheme, TypeRole};
use crate::empty_state::{EmptySize, EmptyState};
use crate::navigation::{AppView, ViewSelected};

pub fn render_load_failure<V: EventEmitter<ViewSelected> + 'static>(
    icon: &'static str,
    title: &str,
    message: &str,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
) -> Div {
    render_page_root(theme).h_full().child(
        EmptyState::new(title.to_string())
            .size(EmptySize::Large)
            .icon(icon)
            .message(message.to_string())
            .action(render_go_back(theme, cx))
            .fill(),
    )
}

pub fn render_go_back<V: EventEmitter<ViewSelected> + 'static>(
    theme: &DerivedTheme,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    div()
        .id("go-back")
        .debug_selector(|| "go-back".into())
        .mt_6()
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
