use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::view::{render_method_button, RED_400};
use super::{Login, Method};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::settings_sheet::controls::TextField;

const AMBER: u32 = 0xfbbf24;

impl Login {
    pub(super) fn render_methods(
        &self,
        theme: &DerivedTheme,
        has_client: bool,
        has_secret: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let login = cx.entity();
        let tab = |id: &'static str, icon: &'static str, label: &'static str, method: Method| {
            let is_active = self.method == method;
            let color = match is_active {
                true => theme.accent,
                false => theme.text_faint,
            };
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .px_3()
                .py_3()
                .text_size(px(12.))
                .font_weight(TypeRole::LabelLarge.weight())
                .text_color(color)
                .border_b_2()
                .border_color(match is_active {
                    true => theme.accent,
                    false => rgba(0x00000000),
                })
                .when(is_active, |this| this.bg(theme.accent.alpha(0.06)))
                .cursor_pointer()
                .on_click({
                    let login = login.clone();
                    move |_, _, cx| login.update(cx, |this, cx| this.show_method(method, cx))
                })
                .child(svg().path(icon).size(px(13.)).text_color(color))
                .child(label)
        };
        let body = match self.method {
            Method::DeviceCode => self.render_device_method(theme, has_client, cx),
            Method::Pkce => self.render_pkce_method(theme, has_client && has_secret, cx),
            Method::TokenImport => self.render_import_method(theme, cx),
        };
        div()
            .mb_6()
            .rounded_xl()
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_overlay)
            .overflow_hidden()
            .text_left()
            .child(
                div()
                    .flex()
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .child(tab(
                        "login-method-device",
                        "icons/smartphone.svg",
                        "Device Code",
                        Method::DeviceCode,
                    ))
                    .child(tab(
                        "login-method-pkce",
                        "icons/globe.svg",
                        "PKCE",
                        Method::Pkce,
                    ))
                    .child(tab(
                        "login-method-import",
                        "icons/import.svg",
                        "Token Import",
                        Method::TokenImport,
                    )),
            )
            .child(div().p_5().child(body))
    }

    fn render_device_method(
        &self,
        theme: &DerivedTheme,
        has_client: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        render_method_notes(
            "Get a code, visit link.tidal.com, and enter it to log in. No redirect URLs needed.",
            "Requires a native app Client ID (Android/desktop). Web player client IDs do not \
             support this flow -- use Token Import instead.",
            theme,
        )
        .child(
            render_method_button("login-custom-code", "Get Login Code", has_client, theme).when(
                has_client,
                |this| {
                    this.on_click(cx.listener(|this, _, _, cx| this.start_custom_login_code(cx)))
                },
            ),
        )
    }

    fn render_pkce_method(
        &self,
        theme: &DerivedTheme,
        has_credentials: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        render_method_notes(
            "Opens TIDAL's login in your browser. After login, copy the redirect URL back here.",
            "Requires both Client ID and Client Secret from a native app (Android redirect URI). \
             Web player credentials will not work.",
            theme,
        )
        .child(
            render_method_button(
                "login-custom-pkce",
                "Login with TIDAL",
                has_credentials,
                theme,
            )
            .when(has_credentials, |this| {
                this.on_click(cx.listener(|this, _, window, cx| this.start_custom_pkce(window, cx)))
            }),
        )
    }

    fn render_import_method(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let Some(inputs) = &self.inputs else {
            return div();
        };
        let has_text = !inputs.curl.read(cx).value().trim().is_empty()
            || !inputs.response.read(cx).value().trim().is_empty();
        let field = |label: &'static str,
                     note: &'static str,
                     paste_id: &'static str,
                     field_id: &'static str,
                     mask_id: &'static str,
                     input: &Entity<InputState>,
                     is_response: bool,
                     is_masked: bool,
                     cx: &mut Context<Self>| {
            div()
                .mb_3()
                .child(
                    div()
                        .mb_1()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(TypeRole::LabelLarge.weight())
                                .text_color(theme.text_faint)
                                .child(label),
                        )
                        .child(
                            div()
                                .id(paste_id)
                                .debug_selector(move || paste_id.to_string())
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_size(px(10.))
                                .text_color(theme.text_faint)
                                .hover(|style| style.text_color(theme.text_primary))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.paste_into(is_response, window, cx)
                                }))
                                .child(
                                    svg()
                                        .path("icons/clipboard-paste.svg")
                                        .size(px(10.))
                                        .text_color(theme.text_faint),
                                )
                                .child("Paste"),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .child(TextField::new(field_id, input).text_size(11.))
                        .when(!input.read(cx).value().is_empty(), |this| {
                            this.child(
                                div()
                                    .id(mask_id)
                                    .debug_selector(move || mask_id.to_string())
                                    .absolute()
                                    .right(px(8.))
                                    .top(px(8.))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.toggle_paste_mask(is_response, window, cx)
                                    }))
                                    .child(
                                        svg()
                                            .path(match is_masked {
                                                true => "icons/eye.svg",
                                                false => "icons/eye-off.svg",
                                            })
                                            .size(px(11.))
                                            .text_color(theme.text_disabled),
                                    ),
                            )
                        }),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .text_size(px(10.))
                        .text_color(theme.text_disabled)
                        .child(note),
                )
        };
        div()
            .child(
                div()
                    .mb_4()
                    .text_size(px(12.))
                    .text_color(theme.text_faint)
                    .child("For web player client IDs or any client that doesn't support Device Code. Paste the cURL and response from your browser's Network tab."),
            )
            .child(field(
                "cURL Command",
                "Provides Client ID.",
                "login-paste-curl",
                "login-curl-field",
                "login-curl-mask",
                &inputs.curl,
                false,
                inputs.is_curl_masked,
                cx,
            ))
            .child(field(
                "Response Body",
                "Provides session tokens (access_token, refresh_token).",
                "login-paste-response",
                "login-response-field",
                "login-response-mask",
                &inputs.response,
                true,
                inputs.is_response_masked,
                cx,
            ))
            .when_some(self.import_error.clone(), |this, message| {
                this.child(
                    div()
                        .id("login-import-error")
                        .debug_selector(|| "login-import-error".into())
                        .mb_3()
                        .text_size(px(11.))
                        .text_color(rgb(RED_400))
                        .child(message),
                )
            })
            .child(
                render_method_button("login-import", "Import Session", has_text, theme)
                    .when(has_text, |this| {
                        this.on_click(cx.listener(|this, _, _, cx| this.start_import(cx)))
                    }),
            )
    }
}

fn render_method_notes(
    description: &'static str,
    requirement: &'static str,
    theme: &DerivedTheme,
) -> Div {
    div()
        .child(
            div()
                .mb_2()
                .text_size(px(12.))
                .text_color(theme.text_faint)
                .child(description),
        )
        .child(
            div()
                .mb_4()
                .text_size(px(11.))
                .text_color(rgb(AMBER).alpha(0.7))
                .child(requirement),
        )
}
