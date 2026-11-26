use gpui_kit::*;

use super::{SettingsSheet, SheetClosed};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::modal::CloseButton;

pub fn render_header(theme: &DerivedTheme, cx: &mut Context<SettingsSheet>) -> impl IntoElement {
    let sheet = cx.entity();
    div()
        .flex()
        .items_center()
        .justify_between()
        .px_6()
        .pt_5()
        .pb_4()
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .text_size(px(20.))
                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                .text_color(theme.text_primary)
                .child("Settings"),
        )
        .child(CloseButton::new("settings-close", move |_, cx| {
            sheet.update(cx, |_, cx| cx.emit(SheetClosed))
        }))
}
