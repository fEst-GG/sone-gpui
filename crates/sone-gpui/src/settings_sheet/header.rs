use std::rc::Rc;

use gpui_kit::*;

use super::controls::{is_ring_visible, render_focus_ring, use_focus_handle, Handler};
use super::{SettingsSheet, SheetClosed};
use crate::appearance::{DerivedTheme, TypeRole};

#[derive(IntoElement)]
struct CloseButton {
    on_click: Handler,
}

impl RenderOnce for CloseButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let focus_handle = use_focus_handle("settings-close", "focus", window, cx);
        let is_ringed = is_ring_visible(&focus_handle, window);
        let (hover_bg, hover_text) = (theme.bg_inset, theme.text_primary);
        div()
            .id("settings-close")
            .debug_selector(|| "settings-close".into())
            .relative()
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .track_focus(&focus_handle)
            .group("settings-close")
            .hover(move |style| style.bg(hover_bg))
            .child(
                svg()
                    .path("icons/x.svg")
                    .size(px(18.))
                    .text_color(theme.text_muted)
                    .group_hover("settings-close", move |style| style.text_color(hover_text)),
            )
            .children(is_ringed.then(|| render_focus_ring(0., 16., &theme)))
            .on_click(move |_, window, cx| (self.on_click)(window, cx))
    }
}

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
        .child(CloseButton {
            on_click: Rc::new(move |_, cx| sheet.update(cx, |_, cx| cx.emit(SheetClosed))),
        })
}
