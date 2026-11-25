use gpui_kit::*;

use super::flow::{CableSpec, CableState, NodeSpec};
use super::view::{AMBER, AMBER_TEXT, GREEN, MONO, RED};
use crate::appearance::{render_tracked_line, DerivedTheme};

const CAPTION_OFFSET: f32 = 18.;

fn cable_color(state: CableState) -> Rgba {
    match state {
        CableState::Pristine => rgb(GREEN),
        CableState::Altered => rgb(AMBER),
        CableState::Lossy => rgb(RED),
    }
}

fn cable_text_color(state: CableState) -> Rgba {
    match state {
        CableState::Altered => rgb(AMBER_TEXT),
        other => cable_color(other),
    }
}

pub(super) fn render_chip(text: &'static str, color: Rgba, theme: &DerivedTheme) -> Div {
    div()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(4.))
        .bg(theme.bg_inset)
        .text_color(color)
        .child(text)
}

pub(super) fn render_node(node: &NodeSpec, theme: &DerivedTheme) -> impl IntoElement {
    let title = node.title;
    div()
        .debug_selector(move || format!("signal-node-{title}"))
        .w(px(120.))
        .flex_shrink_0()
        .px_2()
        .py(px(10.))
        .rounded_lg()
        .border_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_surface)
        .flex()
        .flex_col()
        .items_center()
        .text_center()
        .child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text_faint)
                .child(render_tracked_line(title, 10., 0.05)),
        )
        .child(
            div()
                .mt(px(6.))
                .font_family(MONO)
                .text_size(px(12.))
                .text_color(theme.text_primary)
                .child(node.primary.clone()),
        )
        .children(node.secondary.clone().map(|text| {
            div()
                .font_family(MONO)
                .text_size(px(11.))
                .text_color(theme.text_muted)
                .child(text)
        }))
        .children(node.tertiary.clone().map(|text| {
            div()
                .mt_1()
                .text_size(px(9.))
                .text_color(theme.text_faint)
                .child(text)
        }))
}

pub(super) fn render_cable(cable: &CableSpec, theme: &DerivedTheme) -> impl IntoElement {
    let color = cable_color(cable.state);
    let _ = theme;
    let wire = match cable.state {
        CableState::Pristine => div()
            .w_full()
            .h(px(32.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(div().w_full().h(px(2.)).bg(color))
            .child(div().h(px(3.)))
            .child(div().w_full().h(px(2.)).bg(color)),
        _ => div()
            .relative()
            .w_full()
            .h(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .child(div().w_full().h(px(4.)).bg(color))
            .child(
                div()
                    .absolute()
                    .size(px(20.))
                    .rounded_full()
                    .border_2()
                    .border_color(color)
                    .bg(theme.bg_elevated)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(cable_text_color(cable.state))
                    .child("\u{2573}"),
            ),
    };
    div()
        .relative()
        .flex_1()
        .min_w(px(40.))
        .px_1()
        .flex()
        .flex_col()
        .justify_center()
        .items_center()
        .child(wire)
        .child(
            div()
                .debug_selector(|| format!("signal-caption-{}", cable.caption))
                .absolute()
                .bottom(px(-CAPTION_OFFSET))
                .whitespace_nowrap()
                .font_family(MONO)
                .text_size(px(9.))
                .text_color(cable_text_color(cable.state))
                .child(cable.caption.clone()),
        )
}

pub(super) fn render_legend(theme: &DerivedTheme) -> impl IntoElement {
    let item = |swatch: AnyElement, label: &'static str| {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(swatch)
            .child(label)
    };
    div()
        .debug_selector(|| "signal-legend".to_string())
        .mt(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .gap_4()
        .text_size(px(9.))
        .text_color(theme.text_faint)
        .child(item(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().w_4().h(px(2.)).bg(rgb(GREEN)))
                .child(div().w_4().h(px(2.)).bg(rgb(GREEN)))
                .into_any_element(),
            "PRISTINE",
        ))
        .child(item(
            div().w_4().h(px(3.)).bg(rgb(AMBER)).into_any_element(),
            "ALTERED LOSSLESS",
        ))
        .child(item(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().w_4().h(px(3.)).bg(rgb(RED)))
                .child(div().text_color(rgb(RED).alpha(0.7)).child("\u{2573}"))
                .into_any_element(),
            "LOSSY",
        ))
}
