use std::time::Duration;

use gpui_kit::*;

use super::DiscordTab;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::signal_path::{AMBER, MONO};

pub(super) const SNAP_RELAY: &str = "mkdir -p $XDG_RUNTIME_DIR/snap.sone
socat UNIX-LISTEN:$XDG_RUNTIME_DIR/snap.sone/discord-ipc-0,fork \\
      UNIX-CONNECT:$XDG_RUNTIME_DIR/discord-ipc-0";
const COPIED_DURATION: Duration = Duration::from_millis(1500);

impl DiscordTab {
    pub(super) fn copy_relay(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(SNAP_RELAY.to_string()));
        self.is_copied = true;
        self._copy_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_DURATION).await;
            this.update(cx, |this, cx| {
                this.is_copied = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub(super) fn render_snap_notice(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let amber = rgb(AMBER);
        let accent_border = theme.accent.alpha(0.5);
        let copy_label = match self.is_copied {
            true => "Copied",
            false => "Copy",
        };
        div()
            .debug_selector(|| "snap-notice".into())
            .mx_4()
            .mb(px(14.))
            .px(px(13.))
            .py_3()
            .rounded(px(11.))
            .border_1()
            .border_color(amber.alpha(0.25))
            .bg(amber.alpha(0.1))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.))
                    .child(
                        svg()
                            .path("icons/triangle-alert.svg")
                            .size(px(14.))
                            .flex_shrink_0()
                            .mt(px(2.))
                            .text_color(amber),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(TypeRole::TitleMedium.weight())
                                    .text_color(theme.text_primary)
                                    .child("Snap blocks the connection to Discord"),
                            )
                            .child(
                                div()
                                    .mt_1()
                                    .text_size(px(11.))
                                    .line_height(relative(1.5))
                                    .text_color(theme.text_muted)
                                    .child(
                                        "Strict confinement denies access to Discord's socket. Run this relay before starting SONE, and leave it running:",
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .mt(px(10.))
                    .px(px(13.))
                    .py_3()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_inset)
                    .font_family(MONO)
                    .text_size(px(11.))
                    .line_height(relative(1.6))
                    .text_color(theme.text_secondary)
                    .whitespace_nowrap()
                    .child(SNAP_RELAY),
            )
            .child(
                div()
                    .mt(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_muted)
                            .child("Or install the Flatpak or a native package."),
                    )
                    .child(
                        div()
                            .id("snap-copy")
                            .debug_selector(|| "snap-copy".into())
                            .ml_auto()
                            .flex_shrink_0()
                            .px_3()
                            .py(px(5.))
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border_subtle)
                            .text_size(px(12.))
                            .text_color(theme.text_secondary)
                            .cursor_pointer()
                            .hover(move |style| {
                                style.border_color(accent_border).text_color(theme.text_primary)
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.copy_relay(cx)))
                            .child(copy_label),
                    ),
            )
    }
}
