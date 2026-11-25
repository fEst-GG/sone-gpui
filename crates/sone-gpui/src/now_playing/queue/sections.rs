use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::items::HEADING_HEIGHT;
use super::QueueView;
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};
use crate::navigation::{AppView, ViewSelected};
use crate::playback::PlaybackSource;

const HEADING_SIZE: f32 = 13.;
const HEADING_TRACKING: f32 = 0.05;

fn heading_style(theme: &DerivedTheme) -> Div {
    div()
        .flex()
        .min_w_0()
        .h(px(HEADING_HEIGHT))
        .line_height(px(HEADING_HEIGHT))
        .font_weight(TypeRole::LabelMedium.emphasized_weight())
        .text_color(theme.text_muted)
}

pub fn render_label(text: &str, theme: &DerivedTheme) -> Div {
    heading_style(theme).child(render_tracked_line(
        &text.to_uppercase(),
        HEADING_SIZE,
        HEADING_TRACKING,
    ))
}

pub fn render_heading(text: &str, lead: f32, theme: &DerivedTheme) -> Div {
    div()
        .pt(px(lead))
        .pb(px(12.))
        .child(render_label(text, theme))
}

pub fn render_source_label(
    id: &'static str,
    source: Option<&PlaybackSource>,
    link: Option<AppView>,
    theme: &DerivedTheme,
    cx: &mut Context<QueueView>,
) -> Div {
    let hover_text = theme.text_primary;
    let Some(source) = source else {
        return heading_style(theme).child(render_tracked_line(
            "NEXT UP",
            HEADING_SIZE,
            HEADING_TRACKING,
        ));
    };
    heading_style(theme)
        .child(render_tracked_line(
            "NEXT UP FROM\u{a0}",
            HEADING_SIZE,
            HEADING_TRACKING,
        ))
        .child(
            div()
                .id(id)
                .debug_selector(|| id.to_string())
                .min_w_0()
                .flex()
                .underline()
                .when_some(link, |this, view| {
                    this.hover(move |style| style.text_color(hover_text))
                        .cursor_pointer()
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(ViewSelected(view.clone()));
                        }))
                })
                .child(render_tracked_line(
                    &source.name.to_uppercase(),
                    HEADING_SIZE,
                    HEADING_TRACKING,
                )),
        )
}

pub fn render_next_heading(
    label: Div,
    lead: f32,
    theme: &DerivedTheme,
    cx: &mut Context<QueueView>,
) -> Div {
    let hover_text = theme.text_primary;
    div()
        .pt(px(lead))
        .pb(px(12.))
        .flex()
        .items_center()
        .justify_between()
        .child(label)
        .child(
            div()
                .id("queue-clear")
                .debug_selector(|| "queue-clear".to_string())
                .text_size(px(11.))
                .line_height(px(16.5))
                .font_weight(TypeRole::BodySmall.weight())
                .text_color(theme.text_muted)
                .hover(move |style| style.text_color(hover_text))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.player.update(cx, |player, cx| player.clear_queue(cx));
                }))
                .child("Clear"),
        )
}

pub fn render_divider(label: Div, height: f32) -> Div {
    div().h(px(height)).flex().items_end().pb_3().child(label)
}

pub fn render_empty(theme: &DerivedTheme, lead: f32) -> Div {
    div().pt(px(lead)).child(
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .py_16()
            .child(
                div().mb_3().child(
                    svg()
                        .path("icons/music.svg")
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
                    .child("Queue is empty"),
            ),
    )
}
