use gpui_kit::*;

use super::Layout;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::header::MenuEntry;

impl Layout {
    pub(super) fn render_overlay(
        &self,
        entry: MenuEntry,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("menu-overlay")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000099))
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_entry = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("menu-overlay-card")
                    .w(px(460.))
                    .p_6()
                    .rounded_xl()
                    .bg(theme.bg_elevated)
                    .shadow_2xl()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(TypeRole::TitleMedium.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child(entry.label()),
                    )
                    .child(
                        div()
                            .mt_2()
                            .text_size(px(13.))
                            .font_weight(TypeRole::BodyMedium.weight())
                            .text_color(theme.text_muted)
                            .child("This screen is not available in the native app yet."),
                    ),
            )
    }
}
