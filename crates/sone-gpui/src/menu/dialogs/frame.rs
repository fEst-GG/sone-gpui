use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::DialogEvent;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::menu::item::render_spinner;

const DIALOG_WIDTH: f32 = 520.;
const FADE_DURATION: Duration = Duration::from_millis(150);
const SLIDE_DURATION: Duration = Duration::from_millis(200);
const SLIDE_OFFSET: f32 = 24.;

pub fn render_backdrop<T: EventEmitter<DialogEvent>>(
    panel: Stateful<Div>,
    theme: &DerivedTheme,
    cx: &mut Context<T>,
) -> impl IntoElement {
    let panel = panel
        .w_full()
        .max_w(px(DIALOG_WIDTH))
        .mx_4()
        .bg(theme.bg_surface)
        .rounded_xl()
        .shadow_2xl()
        .overflow_hidden()
        .on_click(|_, _, cx| cx.stop_propagation())
        .with_animation(
            "dialog-panel",
            Animation::new(SLIDE_DURATION).with_easing(ease_out_quint()),
            |this, delta| {
                this.opacity(delta)
                    .relative()
                    .top(px(SLIDE_OFFSET * (1. - delta)))
            },
        );
    render_dimmed_backdrop(panel, 0.7, cx)
}

pub fn render_dimmed_backdrop<T: EventEmitter<DialogEvent>>(
    panel: impl IntoElement,
    opacity: f32,
    cx: &mut Context<T>,
) -> impl IntoElement {
    div()
        .id("dialog-backdrop")
        .debug_selector(|| "dialog-backdrop".into())
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(black().opacity(opacity))
        .occlude()
        .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Dismissed)))
        .on_key_down(cx.listener(|_, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                cx.emit(DialogEvent::Dismissed);
            }
        }))
        .child(panel)
        .with_animation(
            "dialog-backdrop",
            Animation::new(FADE_DURATION),
            |this, delta| this.opacity(delta),
        )
}

pub fn render_title<T: EventEmitter<DialogEvent>>(
    title: &'static str,
    theme: &DerivedTheme,
    cx: &mut Context<T>,
) -> Div {
    let hover_text = theme.text_primary;
    div()
        .flex()
        .items_center()
        .justify_between()
        .px_6()
        .pt_6()
        .pb_4()
        .child(
            div()
                .text_size(px(18.))
                .font_weight(TypeRole::TitleLarge.emphasized_weight())
                .text_color(theme.text_primary)
                .child(title),
        )
        .child(
            div()
                .id("dialog-close")
                .group("dialog-close")
                .p_1()
                .rounded_full()
                .cursor_pointer()
                .child(
                    svg()
                        .path("icons/x.svg")
                        .size(px(20.))
                        .text_color(theme.text_muted)
                        .group_hover("dialog-close", move |style| style.text_color(hover_text)),
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Dismissed))),
        )
}

pub fn render_field(is_focused: bool, theme: &DerivedTheme) -> Div {
    div()
        .w_full()
        .rounded_lg()
        .border_1()
        .border_color(if is_focused {
            theme.text_faint
        } else {
            theme.bg_inset_hover
        })
        .text_color(theme.text_primary)
}

pub fn render_error(error: Option<&'static str>, theme: &DerivedTheme) -> Option<Div> {
    error.map(|error| {
        div()
            .debug_selector(|| "dialog-error".into())
            .text_size(px(13.))
            .text_color(theme.error)
            .child(error)
    })
}

pub fn render_save(is_enabled: bool, is_saving: bool, theme: &DerivedTheme) -> Stateful<Div> {
    let hover_bg = theme.accent_hover;
    div()
        .id("dialog-save")
        .debug_selector(|| "dialog-save".into())
        .px_6()
        .py(px(10.))
        .flex()
        .items_center()
        .gap_2()
        .rounded_full()
        .bg(theme.accent)
        .text_size(px(14.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .text_color(theme.on_accent)
        .map(|this| match is_enabled {
            true => this.cursor_pointer().hover(move |style| style.bg(hover_bg)),
            false => this.opacity(0.4).cursor_not_allowed(),
        })
        .when(is_saving, |this| {
            this.child(render_spinner("dialog-spinner", 16., theme))
        })
        .child("Save")
}

pub fn render_footer(save: Stateful<Div>) -> Div {
    div().flex().justify_end().px_6().pt_2().pb_6().child(save)
}
