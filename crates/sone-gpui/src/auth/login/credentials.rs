use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::view::RED_400;
use super::{Login, Method};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::settings_sheet::controls::TextField;

const EMERALD: u32 = 0x34d399;
const BLUE: u32 = 0x60a5fa;

impl Login {
    pub(super) fn render_credentials(
        &self,
        theme: &DerivedTheme,
        has_client: bool,
        has_secret: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(inputs) = &self.inputs else {
            return div();
        };
        let is_import = self.method == Method::TokenImport;
        let label = |text: &'static str, note: &'static str| {
            div()
                .mb_1()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .gap(px(4.))
                        .text_size(px(12.))
                        .text_color(theme.text_faint)
                        .child(text)
                        .when(text == "Client ID", |this| {
                            this.child(div().text_color(rgb(RED_400).alpha(0.7)).child("*"))
                        }),
                )
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(theme.text_disabled)
                        .child(note),
                )
        };
        let placeholder_field = |text: &'static str| {
            div()
                .w_full()
                .px(px(10.))
                .py(px(8.))
                .rounded_md()
                .bg(theme.bg_inset)
                .border_1()
                .border_color(theme.border_subtle)
                .text_size(px(13.))
                .text_color(theme.text_faint)
                .child(text)
        };
        let eye = match inputs.is_secret_shown {
            true => "icons/eye-off.svg",
            false => "icons/eye.svg",
        };
        let hint = (has_client && !is_import).then(|| {
            let hint_id = match has_secret {
                true => "login-hint-hi-res",
                false => "login-hint-lossless",
            };
            let (color, lead, rest) = match has_secret {
                true => (
                    EMERALD,
                    "Hi-Res mode:",
                    " Up to 24-bit/192kHz with automatic token refresh.",
                ),
                false => (
                    BLUE,
                    "Lossless mode:",
                    " CD quality (16-bit/44.1kHz). Add a Client Secret for Hi-Res.",
                ),
            };
            div()
                .id(hint_id)
                .debug_selector(move || hint_id.to_string())
                .mt_4()
                .flex()
                .items_start()
                .gap_2()
                .p(px(10.))
                .rounded_lg()
                .border_1()
                .border_color(rgb(color).alpha(0.3))
                .bg(rgb(color).alpha(0.1))
                .text_size(px(12.))
                .text_color(rgb(color))
                .child(
                    svg()
                        .path("icons/info.svg")
                        .size(px(14.))
                        .mt(px(2.))
                        .text_color(rgb(color)),
                )
                .child(
                    div()
                        .child(div().font_weight(TypeRole::LabelLarge.weight()).child(lead))
                        .child(rest),
                )
        });
        div()
            .mb_4()
            .p_5()
            .rounded_xl()
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_overlay)
            .text_left()
            .when(is_import, |this| this.opacity(0.7))
            .child(
                div()
                    .mb_4()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        svg()
                            .path("icons/key-round.svg")
                            .size(px(16.))
                            .text_color(theme.accent),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(TypeRole::LabelLarge.weight())
                            .text_color(theme.text_primary)
                            .child("API Credentials"),
                    )
                    .when(is_import, |this| {
                        this.child(
                            div()
                                .ml_auto()
                                .text_size(px(10.))
                                .text_color(theme.text_faint)
                                .child("Extracted from pasted data"),
                        )
                    }),
            )
            .child(label("Client ID", "Required"))
            .child(match is_import {
                true => placeholder_field("Auto-extracted from cURL").into_any_element(),
                false => TextField::new("login-client-id", &inputs.client_id)
                    .text_size(13.)
                    .into_any_element(),
            })
            .child(div().mt_3())
            .child(label("Client Secret", "Optional -- enables Hi-Res"))
            .child(match is_import {
                true => placeholder_field("Auto-extracted from cURL").into_any_element(),
                false => div()
                    .relative()
                    .child(
                        TextField::new("login-client-secret", &inputs.client_secret).text_size(13.),
                    )
                    .child(
                        div()
                            .id("login-toggle-secret")
                            .debug_selector(|| "login-toggle-secret".into())
                            .absolute()
                            .right(px(10.))
                            .top(px(8.))
                            .cursor_pointer()
                            .on_click(
                                cx.listener(|this, _, window, cx| this.toggle_secret(window, cx)),
                            )
                            .child(svg().path(eye).size(px(15.)).text_color(theme.text_faint)),
                    )
                    .into_any_element(),
            })
            .children(hint)
            .child(
                div()
                    .mt_3()
                    .text_size(px(11.))
                    .text_color(theme.text_disabled)
                    .child("Credentials are stored locally and only sent to TIDAL's auth servers."),
            )
    }
}
