use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::DialogEvent;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::menu::item::render_spinner;
use crate::modal::{CloseButton, Modal, ModalHeader};

pub const DIALOG_WIDTH: f32 = 520.;

pub fn render_dialog<T: EventEmitter<DialogEvent>>(
    selector: &'static str,
    width: f32,
    cx: &mut Context<T>,
) -> Modal {
    Modal::new("dialog-backdrop", dismiss(cx)).panel(move |panel| {
        panel
            .debug_selector(move || selector.into())
            .w_full()
            .max_w(px(width))
            .mx_4()
    })
}

pub fn render_title<T: EventEmitter<DialogEvent>>(
    title: &'static str,
    cx: &mut Context<T>,
) -> ModalHeader {
    ModalHeader::new(title, CloseButton::new("dialog-close", dismiss(cx)))
}

fn dismiss<T: EventEmitter<DialogEvent>>(
    cx: &mut Context<T>,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let dialog = cx.entity();
    move |_, cx| dialog.update(cx, |_, cx| cx.emit(DialogEvent::Dismissed))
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
        .when(is_saving, |this| this.child(render_spinner(16., theme)))
        .child("Save")
}

pub fn render_footer(save: Stateful<Div>) -> Div {
    div().flex().justify_end().px_6().pt_2().pb_6().child(save)
}
