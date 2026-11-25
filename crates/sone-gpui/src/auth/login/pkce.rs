use gpui_kit::*;
use sone_core::SoneError;
use tidal_client::embedded_config;
use tidal_client::pkce::{
    build_auth_params, parse_redirect_code, PkceAuthParams, RedirectError, REDIRECT_URI,
};

use super::device::SessionOrigin;
use super::{flatten, Login, Step};
use crate::auth::session::ClientCredentials;
use crate::backend::AppState;

pub(super) const INVALID_GRANT_MESSAGE: &str =
    "TIDAL did not accept this URL. It has expired, was already \
     used or belongs to another sign-in attempt. Open TIDAL Login to get a new one.";

pub(super) struct PkceAttempt {
    pub(super) params: PkceAuthParams,
    credentials: ClientCredentials,
}

impl Login {
    pub(super) fn start_embedded_pkce(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !embedded_config::has_pkce_keys() {
            self.fail_with("PKCE credentials are not embedded in this build".into(), cx);
            return;
        }
        self.start_pkce(ClientCredentials::from_embedded_pkce_config(), window, cx);
    }

    pub(super) fn start_custom_pkce(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(inputs) = &self.inputs else {
            return;
        };
        let credentials = inputs.credentials(cx);
        if credentials.client_id.is_empty() {
            self.fail_with("Client ID is required.".into(), cx);
            return;
        }
        if credentials.client_secret.is_empty() {
            self.fail_with("Client Secret is required for PKCE.".into(), cx);
            return;
        }
        self.start_pkce(credentials, window, cx);
    }

    fn start_pkce(
        &mut self,
        credentials: ClientCredentials,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.step, Step::Idle | Step::CodeRequest) {
            return;
        }
        self.poll_task = None;
        self.set_redirect_url(String::new(), window, cx);
        let params = build_auth_params(&credentials.client_id);
        cx.open_url(&params.authorize_url);
        self.pkce_attempt = Some(PkceAttempt {
            params,
            credentials,
        });
        self.error = None;
        self.has_credential_error = false;
        self.step = Step::PkcePending;
        cx.notify();
    }

    pub(super) fn reopen_authorize_url(&mut self, cx: &mut Context<Self>) {
        if let Some(attempt) = &self.pkce_attempt {
            cx.open_url(&attempt.params.authorize_url);
            self.error = None;
            cx.notify();
        }
    }

    pub(super) fn paste_redirect_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            self.error = None;
            self.set_redirect_url(text, window, cx);
        }
    }

    pub(super) fn set_redirect_url(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(inputs) = &self.inputs else {
            return;
        };
        inputs
            .redirect_url
            .update(cx, |input, cx| input.set_value(text, window, cx));
        cx.notify();
    }

    pub(super) fn submit_redirect_url(&mut self, cx: &mut Context<Self>) {
        let (Step::PkcePending, Some(inputs), Some(attempt)) =
            (&self.step, &self.inputs, &self.pkce_attempt)
        else {
            return;
        };
        let text = inputs.redirect_url.read(cx).value();
        if text.trim().is_empty() {
            return;
        }
        let code = match parse_redirect_code(&text) {
            Ok(code) => code,
            Err(error) => {
                self.error = Some(describe_redirect_error(error).into());
                cx.notify();
                return;
            }
        };
        let params = attempt.params.clone();
        let credentials = attempt.credentials.clone();
        let client = AppState::global(cx).tidal_client.clone();
        let exchange = AppState::global(cx).spawn(async move {
            client.set_credentials(&credentials.client_id, &credentials.client_secret);
            client
                .exchange_pkce_code(
                    &code,
                    &params.code_verifier,
                    REDIRECT_URI,
                    &params.client_unique_key,
                )
                .await
        });
        self.error = None;
        self.step = Step::CodeExchange;
        cx.notify();
        self.poll_task = Some(cx.spawn(async move |this, cx| {
            let result = flatten(exchange.await);
            this.update(cx, |this, cx| match result {
                Ok(tokens) => {
                    this.credentials = this.pkce_attempt.take().map(|attempt| attempt.credentials);
                    this.finish(tokens, SessionOrigin::PkceLogin, cx);
                }
                Err(error) if has_error_code(&error, "invalid_grant") => {
                    this.return_to_redirect_form(INVALID_GRANT_MESSAGE.into(), cx)
                }
                Err(error) if has_error_code(&error, "invalid_client") => this.fail(error, cx),
                Err(error) => this.return_to_redirect_form(error.to_string(), cx),
            })
            .ok();
        }));
    }

    fn return_to_redirect_form(&mut self, message: String, cx: &mut Context<Self>) {
        self.step = Step::PkcePending;
        self.error = Some(message.into());
        cx.notify();
    }
}

fn describe_redirect_error(error: RedirectError) -> String {
    match error {
        RedirectError::WrongAddress => {
            format!("This is not the redirect URL. It starts with {REDIRECT_URI}.")
        }
        RedirectError::Refusal(message) => format!("TIDAL refused the sign-in: {message}"),
        RedirectError::MissingCode => "Could not find authorization code in the URL.".into(),
    }
}

fn has_error_code(error: &SoneError, code: &str) -> bool {
    matches!(error, SoneError::Api { body, .. } if body.contains(code))
}
