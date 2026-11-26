use gpui_kit::*;

use crate::button::Button;
use crate::empty_state::{EmptySize, EmptyState};

pub fn render_load_error<V: 'static>(
    title: &str,
    message: &str,
    retry_selector: &'static str,
    back: Option<AnyElement>,
    cx: &mut Context<V>,
    on_retry: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> EmptyState {
    let actions = div()
        .mt_6()
        .flex()
        .items_center()
        .gap_3()
        .child(render_retry_button(retry_selector, cx, on_retry))
        .children(back);
    EmptyState::new(title.to_string())
        .size(EmptySize::Large)
        .icon("icons/circle-alert.svg")
        .message(message.to_string())
        .action(actions)
}

fn render_retry_button<V: 'static>(
    selector: &'static str,
    cx: &mut Context<V>,
    on_retry: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Button {
    Button::new(selector, "Retry")
        .selector(selector)
        .on_click(cx.listener(move |this, _, _, cx| on_retry(this, cx)))
}
