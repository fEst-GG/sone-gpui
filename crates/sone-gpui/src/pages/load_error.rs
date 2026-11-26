use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::empty_state::{EmptySize, EmptyState};

pub fn render_load_error<V: 'static>(
    title: &str,
    message: &str,
    retry_selector: &'static str,
    back: Option<AnyElement>,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
    on_retry: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> EmptyState {
    let actions = div()
        .mt_6()
        .flex()
        .items_center()
        .gap_3()
        .child(render_retry_button(retry_selector, theme, cx, on_retry))
        .children(back);
    EmptyState::new(title.to_string())
        .size(EmptySize::Large)
        .icon("icons/circle-alert.svg")
        .message(message.to_string())
        .action(actions)
}

fn render_retry_button<V: 'static>(
    selector: &'static str,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
    on_retry: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    div()
        .id(selector)
        .debug_selector(move || selector.into())
        .px_6()
        .py_2()
        .rounded_full()
        .bg(theme.text_primary)
        .text_color(theme.bg_base)
        .text_size(px(14.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .cursor_pointer()
        .child("Retry")
        .on_click(cx.listener(move |this, _, _, cx| on_retry(this, cx)))
}
