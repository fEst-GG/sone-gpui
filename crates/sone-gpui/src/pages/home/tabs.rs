use gpui_kit::*;

use super::{Home, HomeTab};
use crate::appearance::{DerivedTheme, TypeRole};

pub fn render_tabs(
    tabs: &[HomeTab],
    active_slug: &str,
    bottom_margin: f32,
    theme: &DerivedTheme,
    cx: &mut Context<Home>,
) -> Div {
    let row = div().flex().gap_2().mb(px(bottom_margin));
    row.children(tabs.iter().map(|tab| {
        let is_active = tab.slug == active_slug;
        let slug = tab.slug.clone();
        let pill = div()
            .id(SharedString::from(format!("home-tab-{}", tab.slug)))
            .px_4()
            .py_2()
            .rounded_full()
            .cursor_pointer()
            .text_size(px(14.))
            .font_weight(TypeRole::LabelLarge.emphasized_weight())
            .child(tab.name.clone())
            .on_click(cx.listener(move |this, _, _, cx| this.select_tab(&slug, cx)));
        if is_active {
            pill.bg(theme.text_primary).text_color(theme.bg_base)
        } else {
            let hover_bg = theme.bg_surface_hover;
            pill.bg(theme.bg_surface_hover.alpha(0.6))
                .text_color(theme.text_primary)
                .hover(move |style| style.bg(hover_bg))
        }
    }))
}

pub fn render_retry(theme: &DerivedTheme, message: &str, cx: &mut Context<Home>) -> Div {
    let accent_border = theme.accent.alpha(0.5);
    let hover_text = theme.text_primary;
    div()
        .py_20()
        .text_center()
        .child(
            div()
                .text_size(px(14.))
                .font_weight(TypeRole::TitleSmall.emphasized_weight())
                .text_color(theme.text_primary)
                .child("Couldn't load Home"),
        )
        .child(
            div()
                .mt_1()
                .text_size(px(12.))
                .text_color(theme.text_faint)
                .child(message.to_string()),
        )
        .child(
            div().mt_4().flex().justify_center().child(
                div()
                    .id("home-retry")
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
                    .on_click(cx.listener(|this, _, _, cx| this.retry(cx))),
            ),
        )
}
