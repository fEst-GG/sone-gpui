use gpui_kit::*;

use super::load_error::render_load_error;
use super::page::render_page_root;
use crate::appearance::{cover_glow, DerivedTheme, TypeRole};
use crate::navigation::{AppView, ViewSelected};

pub fn render_load_failure<V: EventEmitter<ViewSelected> + 'static>(
    title: &str,
    message: &str,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
    on_retry: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Div {
    let back = render_secondary_go_back(theme, cx).into_any_element();
    render_page_root(theme)
        .h_full()
        .child(render_load_error(title, message, "retry", Some(back), theme, cx, on_retry).fill())
}

pub fn render_secondary_go_back<V: EventEmitter<ViewSelected> + 'static>(
    theme: &DerivedTheme,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    div()
        .id("go-back")
        .debug_selector(|| "go-back".into())
        .px_6()
        .py_2()
        .rounded_full()
        .border_1()
        .border_color(theme.border_subtle)
        .text_color(theme.text_secondary)
        .text_size(px(14.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .cursor_pointer()
        .hover({
            let accent_border = theme.accent.alpha(0.5);
            let hover_text = theme.text_primary;
            move |style| style.border_color(accent_border).text_color(hover_text)
        })
        .child("Go back")
        .on_click(cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Home))))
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
