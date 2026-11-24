mod view;

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use sone_core::SoneError;
use tidal_client::embedded_config;
use tidal_client::tidal_api::AuthTokens;

use super::session::{check_session, configure_client, store_login_tokens, SessionStatus};
use crate::backend::AppState;

const MIN_POLL_INTERVAL_SECS: u64 = 5;

pub struct SignedIn;

enum Step {
    Idle,
    CodeRequest,
    DevicePending {
        user_code: SharedString,
        verification_uri: SharedString,
    },
    TokenExchange,
}

pub struct Login {
    step: Step,
    error: Option<SharedString>,
    poll_task: Option<Task<()>>,
}

impl EventEmitter<SignedIn> for Login {}

impl Login {
    pub fn new() -> Self {
        Self {
            step: Step::Idle,
            error: None,
            poll_task: None,
        }
    }

    fn start_login_code(&mut self, cx: &mut Context<Self>) {
        if !embedded_config::has_stream_keys() {
            self.error = Some("No embedded credentials available.".into());
            cx.notify();
            return;
        }
        self.error = None;
        self.step = Step::CodeRequest;
        cx.notify();

        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let response = state.spawn(async move {
            let mut client = client.lock().await;
            client.set_credentials(
                &embedded_config::stream_key_a(),
                &embedded_config::stream_key_b(),
            );
            client.start_device_auth().await
        });
        self.poll_task = Some(cx.spawn(async move |this, cx| {
            let response = match flatten(response.await) {
                Ok(response) => response,
                Err(message) => {
                    this.update(cx, |this, cx| this.fail(message, cx)).ok();
                    return;
                }
            };
            let verification_uri = ensure_url(&response.verification_uri);
            let browser_uri = response
                .verification_uri_complete
                .as_deref()
                .map(ensure_url)
                .unwrap_or_else(|| verification_uri.clone());
            let interval = Duration::from_secs(response.interval.max(MIN_POLL_INTERVAL_SECS));
            let device_code = response.device_code;
            this.update(cx, |this, cx| {
                this.step = Step::DevicePending {
                    user_code: response.user_code.into(),
                    verification_uri: verification_uri.into(),
                };
                cx.open_url(&browser_uri);
                cx.notify();
            })
            .ok();

            loop {
                cx.background_executor().timer(interval).await;
                let poll = cx.read_global(|state: &AppState, _| {
                    let client = state.tidal_client.clone();
                    let device_code = device_code.clone();
                    state.spawn(
                        async move { client.lock().await.poll_device_token(&device_code).await },
                    )
                });
                match poll.await {
                    Ok(Err(e)) if e.is_network() => {
                        log::warn!("[login] poll failed, trying again: {e}");
                        continue;
                    }
                    poll => match flatten(poll) {
                        Ok(None) => continue,
                        Ok(Some(tokens)) => {
                            this.update(cx, |this, cx| this.finish_login_code(tokens, cx))
                                .ok();
                            return;
                        }
                        Err(message) => {
                            this.update(cx, |this, cx| this.fail(message, cx)).ok();
                            return;
                        }
                    },
                }
            }
        }));
    }

    fn finish_login_code(&mut self, tokens: AuthTokens, cx: &mut Context<Self>) {
        self.poll_task = None;
        self.step = Step::TokenExchange;
        cx.notify();
        let state = AppState::global(cx);
        let settings = match store_login_tokens(&state.settings_path, &state.crypto, tokens) {
            Ok(settings) => settings,
            Err(message) => {
                self.fail(message, cx);
                return;
            }
        };
        let client = state.tidal_client.clone();
        let settings_path = state.settings_path.clone();
        let crypto = Arc::clone(&state.crypto);
        let configured = state.spawn(async move {
            configure_client(&mut *client.lock().await, &settings, settings_path, crypto);
        });
        cx.spawn(async move |this, cx| {
            if let Err(message) = configured.await {
                log::warn!("[login] the client was not configured: {message}");
            }
            let status = cx.update(check_session).await;
            this.update(cx, |this, cx| match status {
                SessionStatus::Invalid => {
                    this.fail("TIDAL rejected the new session. Try again.".into(), cx)
                }
                SessionStatus::Active { .. } | SessionStatus::Unknown => cx.emit(SignedIn),
            })
            .ok();
        })
        .detach();
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.poll_task = None;
        self.step = Step::Idle;
        self.error = Some(message.into());
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.poll_task = None;
        self.step = Step::Idle;
        self.error = None;
        cx.notify();
    }
}

fn flatten<T>(result: Result<Result<T, SoneError>, String>) -> Result<T, String> {
    result.and_then(|inner| inner.map_err(|e| e.to_string()))
}

fn ensure_url(uri: &str) -> String {
    if uri.starts_with("http") {
        uri.to_string()
    } else {
        format!("https://{uri}")
    }
}

#[cfg(test)]
mod tests {
    use super::ensure_url;

    #[test]
    fn a_bare_host_gets_an_https_scheme() {
        assert_eq!(
            ensure_url("link.tidal.com/ABCDE"),
            "https://link.tidal.com/ABCDE"
        );
        assert_eq!(
            ensure_url("https://link.tidal.com"),
            "https://link.tidal.com"
        );
    }
}
