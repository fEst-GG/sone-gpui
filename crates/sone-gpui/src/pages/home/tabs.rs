use gpui_kit::*;

use super::{Home, HomeTab};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::empty_state::EmptyState;
use crate::tab::Tab;

pub fn render_tabs(
    tabs: &[HomeTab],
    active_slug: &str,
    bottom_margin: f32,
    cx: &mut Context<Home>,
) -> Div {
    let row = div().flex().gap_2().mb(px(bottom_margin));
    row.children(tabs.iter().map(|tab| {
        let slug = tab.slug.clone();
        Tab::new(
            SharedString::from(format!("home-tab-{}", tab.slug)),
            tab.name.clone(),
        )
        .active(tab.slug == active_slug)
        .on_click(cx.listener(move |this, _, _, cx| this.select_tab(&slug, cx)))
    }))
}

pub fn render_retry(message: &str, cx: &mut Context<Home>) -> EmptyState {
    EmptyState::new("Couldn't load Home")
        .message(message.to_string())
        .action(render_retry_button(cx))
}

fn render_retry_button(cx: &mut Context<Home>) -> impl IntoElement {
    let theme = *DerivedTheme::global(cx);
    let accent_border = theme.accent.alpha(0.5);
    let hover_text = theme.text_primary;
    div()
        .id("home-retry")
        .mt_4()
        .px_4()
        .py_2()
        .rounded_full()
        .border_1()
        .border_color(theme.border_subtle)
        .text_size(px(12.))
        .font_weight(TypeRole::LabelMedium.emphasized_weight())
        .text_color(theme.text_secondary)
        .cursor_pointer()
        .hover(move |style| style.border_color(accent_border).text_color(hover_text))
        .child("Retry")
        .on_click(cx.listener(|this, _, _, cx| this.retry(cx)))
}
