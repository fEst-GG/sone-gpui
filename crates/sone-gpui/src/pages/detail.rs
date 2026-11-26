use gpui_kit::*;

use super::load_error::render_load_error;
use super::page::render_page_root;
use crate::appearance::{cover_glow, DerivedTheme};
use crate::button::{Button, ButtonVariant};
use crate::navigation::{AppView, ViewSelected};

pub fn render_load_failure<V: EventEmitter<ViewSelected> + 'static>(
    title: &str,
    message: &str,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
    on_retry: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Div {
    let back = render_secondary_go_back(cx).into_any_element();
    render_page_root(theme)
        .h_full()
        .child(render_load_error(title, message, "retry", Some(back), cx, on_retry).fill())
}

pub fn render_secondary_go_back<V: EventEmitter<ViewSelected> + 'static>(
    cx: &mut Context<V>,
) -> Button {
    render_go_back(cx).variant(ButtonVariant::Secondary)
}

pub fn render_go_back<V: EventEmitter<ViewSelected> + 'static>(cx: &mut Context<V>) -> Button {
    Button::new("go-back", "Go back")
        .selector("go-back")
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
