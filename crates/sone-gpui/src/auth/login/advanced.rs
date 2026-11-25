use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::pkce::REDIRECT_URI;

use super::view::render_error;
use super::{Login, View};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::auth::session::ClientCredentials;
use crate::backend::AppState;

const MASK_THRESHOLD: usize = 200;

pub(super) struct Inputs {
    pub(super) client_id: Entity<InputState>,
    pub(super) client_secret: Entity<InputState>,
    pub(super) curl: Entity<InputState>,
    pub(super) response: Entity<InputState>,
    pub(super) redirect_url: Entity<InputState>,
    pub(super) is_secret_shown: bool,
    pub(super) is_curl_masked: bool,
    pub(super) is_response_masked: bool,
    _subscriptions: Vec<Subscription>,
}

impl Inputs {
    fn new(window: &mut Window, cx: &mut Context<Login>) -> Self {
        let saved_settings = AppState::global(cx)
            .settings_file
            .load()
            .unwrap_or_default();
        let client_id = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Your TIDAL app Client ID")
                .default_value(saved_settings.client_id)
        });
        let client_secret = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Leave blank for Lossless (CD quality)")
                .masked(true)
                .default_value(saved_settings.client_secret)
        });
        let curl = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Right-click token request → Copy as cURL")
        });
        let response = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Same request → Response tab → copy JSON")
        });
        let redirect_url = cx
            .new(|cx| InputState::new(window, cx).placeholder(format!("{REDIRECT_URI}?code=...")));
        let mut subscriptions = vec![
            cx.subscribe(&client_id, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&client_secret, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&redirect_url, |this, _, event: &InputEvent, cx| {
                match event {
                    InputEvent::Change => this.error = None,
                    InputEvent::PressEnter { .. } => this.submit_redirect_url(cx),
                    _ => {}
                }
                cx.notify();
            }),
        ];
        for paste_input in [&curl, &response] {
            subscriptions.push(cx.subscribe_in(
                paste_input,
                window,
                |this, input, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.handle_paste_change(input, window, cx);
                    }
                },
            ));
        }
        Self {
            client_id,
            client_secret,
            curl,
            response,
            redirect_url,
            is_secret_shown: false,
            is_curl_masked: false,
            is_response_masked: false,
            _subscriptions: subscriptions,
        }
    }

    fn set_paste_masked(&mut self, input: &Entity<InputState>, is_masked: bool) {
        match *input == self.curl {
            true => self.is_curl_masked = is_masked,
            false => self.is_response_masked = is_masked,
        }
    }

    pub(super) fn curl_text(&self, cx: &App) -> String {
        self.curl.read(cx).value().to_string()
    }

    pub(super) fn response_text(&self, cx: &App) -> String {
        self.response.read(cx).value().to_string()
    }

    pub(super) fn credentials(&self, cx: &App) -> ClientCredentials {
        ClientCredentials {
            client_id: self.client_id.read(cx).value().trim().to_string(),
            client_secret: self.client_secret.read(cx).value().trim().to_string(),
        }
    }
}

impl Login {
    pub(super) fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inputs.is_none() {
            self.inputs = Some(Inputs::new(window, cx));
        }
    }

    pub(super) fn start_custom_login_code(&mut self, cx: &mut Context<Self>) {
        let Some(inputs) = &self.inputs else {
            return;
        };
        let credentials = inputs.credentials(cx);
        if credentials.client_id.is_empty() {
            self.fail_with("Client ID is required.".into(), cx);
            return;
        }
        self.start_login_code(credentials, cx);
    }

    pub(super) fn toggle_secret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(inputs) = &mut self.inputs else {
            return;
        };
        inputs.is_secret_shown = !inputs.is_secret_shown;
        let is_masked = !inputs.is_secret_shown;
        inputs
            .client_secret
            .update(cx, |input, cx| input.set_masked(is_masked, window, cx));
        cx.notify();
    }

    pub(super) fn toggle_paste_mask(
        &mut self,
        is_response: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(inputs) = &mut self.inputs else {
            return;
        };
        let input = match is_response {
            true => inputs.response.clone(),
            false => inputs.curl.clone(),
        };
        let is_masked = match is_response {
            true => !inputs.is_response_masked,
            false => !inputs.is_curl_masked,
        };
        inputs.set_paste_masked(&input, is_masked);
        input.update(cx, |input, cx| input.set_masked(is_masked, window, cx));
        cx.notify();
    }

    fn handle_paste_change(
        &mut self,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.import_error = None;
        if input.read(cx).value().len() > MASK_THRESHOLD {
            input.update(cx, |input, cx| input.set_masked(true, window, cx));
            if let Some(inputs) = &mut self.inputs {
                inputs.set_paste_masked(input, true);
            }
        }
        cx.notify();
    }

    pub(super) fn paste_into(
        &mut self,
        response: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let Some(inputs) = &self.inputs else {
            return;
        };
        let target = match response {
            true => inputs.response.clone(),
            false => inputs.curl.clone(),
        };
        target.update(cx, |input, cx| input.set_value(text, window, cx));
        self.handle_paste_change(&target, window, cx);
    }

    pub(super) fn render_advanced(&mut self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let Some(inputs) = &self.inputs else {
            return div();
        };
        let client_id = inputs.client_id.read(cx).value().trim().to_string();
        let has_secret = !inputs.client_secret.read(cx).value().trim().is_empty();
        let has_client = !client_id.is_empty();
        let credentials_card = self.render_credentials(theme, has_client, has_secret, cx);
        let method_card = self.render_methods(theme, has_client, has_secret, cx);
        div()
            .when(self.has_defaults, |this| {
                this.child(
                    div()
                        .id("login-back")
                        .debug_selector(|| "login-back".into())
                        .mb_4()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .text_color(theme.text_faint)
                        .hover(|style| style.text_color(theme.text_muted))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.show_view(View::Simple, cx)))
                        .child(
                            svg()
                                .path("icons/arrow-left.svg")
                                .size(px(14.))
                                .text_color(theme.text_faint),
                        )
                        .child("Back"),
                )
            })
            .child(
                div()
                    .mb_2()
                    .text_size(px(18.))
                    .line_height(px(28.))
                    .font_weight(TypeRole::BodyLarge.weight())
                    .text_color(theme.text_muted)
                    .child("Connect your TIDAL account to start streaming"),
            )
            .child(
                div()
                    .id("login-help")
                    .debug_selector(|| "login-help".into())
                    .mb_6()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .text_size(px(13.))
                    .text_color(theme.accent.alpha(0.7))
                    .hover(|style| style.text_color(theme.accent))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.is_help_open = true;
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path("icons/circle-help.svg")
                            .size(px(14.))
                            .text_color(theme.accent.alpha(0.7)),
                    )
                    .child("What are Client ID and Client Secret?"),
            )
            .child(credentials_card)
            .child(method_card)
            .when_some(self.error.clone(), |this, error| {
                this.child(render_error(error, false, false, cx))
            })
    }
}
