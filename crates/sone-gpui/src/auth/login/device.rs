use std::time::Duration;

use gpui_kit::*;
use tidal_client::embedded_config;
use tidal_client::tidal_api::{AuthTokens, DevicePoll};

use super::{flatten, Login, SignedIn, Step};
use crate::auth::session::{
    check_session, configure_client, store_imported_tokens, store_login_tokens, store_pkce_tokens,
    ClientCredentials, SessionStatus,
};
use crate::backend::AppState;
use sone_core::SoneError;

const MIN_POLL_INTERVAL_SECS: u64 = 5;
const SLOW_DOWN_STEP: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
pub(super) enum SessionOrigin {
    DeviceLogin,
    PkceLogin,
    Import,
}

impl Login {
    pub(super) fn start_embedded_login_code(&mut self, cx: &mut Context<Self>) {
        if !embedded_config::has_stream_keys() {
            self.fail_with("No embedded credentials available.".into(), cx);
            return;
        }
        self.start_login_code(ClientCredentials::from_embedded_config(), cx);
    }

    pub(super) fn start_login_code(
        &mut self,
        credentials: ClientCredentials,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.step, Step::CodeRequest) {
            return;
        }
        self.error = None;
        self.has_credential_error = false;
        self.step = Step::CodeRequest;
        cx.notify();

        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let request_credentials = credentials.clone();
        let response = state.spawn(async move {
            client.set_credentials(
                &request_credentials.client_id,
                &request_credentials.client_secret,
            );
            client.start_device_auth().await
        });
        self.poll_task = Some(cx.spawn(async move |this, cx| {
            let response = match flatten(response.await) {
                Ok(response) => response,
                Err(error) => {
                    this.update(cx, |this, cx| this.fail(error, cx)).ok();
                    return;
                }
            };
            let verification_uri = ensure_url(&response.verification_uri);
            let browser_uri = response
                .verification_uri_complete
                .as_deref()
                .map(ensure_url)
                .unwrap_or_else(|| verification_uri.clone());
            let poll_interval = Duration::from_secs(response.interval.max(MIN_POLL_INTERVAL_SECS));
            let deadline =
                cx.background_executor().now() + Duration::from_secs(response.expires_in);
            let device_code = response.device_code;
            this.update(cx, |this, cx| {
                this.step = Step::DevicePending {
                    user_code: response.user_code.into(),
                    verification_uri: verification_uri.into(),
                };
                this.credentials = Some(credentials);
                this.poll_interval = poll_interval;
                cx.open_url(&browser_uri);
                cx.notify();
            })
            .ok();

            loop {
                let Ok(interval) = this.read_with(cx, |this, _| this.poll_interval) else {
                    return;
                };
                cx.background_executor().timer(interval).await;
                if cx.background_executor().now() >= deadline {
                    this.update(cx, |this, cx| this.expire_code(cx)).ok();
                    return;
                }
                let poll = cx.read_global(|state: &AppState, _| {
                    let client = state.tidal_client.clone();
                    let device_code = device_code.clone();
                    state.spawn(async move { client.poll_device_token(&device_code).await })
                });
                match poll.await {
                    Ok(Err(e)) if e.is_network() => {
                        log::warn!("[login] poll failed, trying again: {e}");
                        continue;
                    }
                    poll => match flatten(poll) {
                        Ok(DevicePoll::Pending) => continue,
                        Ok(DevicePoll::Expired) => {
                            this.update(cx, |this, cx| this.expire_code(cx)).ok();
                            return;
                        }
                        Ok(DevicePoll::SlowDown) => {
                            this.update(cx, |this, _| this.poll_interval += SLOW_DOWN_STEP)
                                .ok();
                            continue;
                        }
                        Ok(DevicePoll::Authorized(tokens)) => {
                            this.update(cx, |this, cx| {
                                this.finish(tokens, SessionOrigin::DeviceLogin, cx)
                            })
                            .ok();
                            return;
                        }
                        Err(error) => {
                            this.update(cx, |this, cx| this.fail(error, cx)).ok();
                            return;
                        }
                    },
                }
            }
        }));
    }

    fn expire_code(&mut self, cx: &mut Context<Self>) {
        self.poll_task = None;
        self.step = Step::DeviceExpired;
        cx.notify();
    }

    pub(super) fn restart_login_code(&mut self, cx: &mut Context<Self>) {
        let Some(credentials) = self.credentials.take() else {
            self.step = Step::Idle;
            cx.notify();
            return;
        };
        self.start_login_code(credentials, cx);
    }

    pub(super) fn finish(
        &mut self,
        tokens: AuthTokens,
        origin: SessionOrigin,
        cx: &mut Context<Self>,
    ) {
        self.poll_task = None;
        self.step = Step::TokenExchange;
        cx.notify();
        let token_user_id = tokens.user_id;
        let state = AppState::global(cx);
        let Some(credentials) = self.credentials.take() else {
            self.fail_with("The sign-in was interrupted. Try again.".into(), cx);
            return;
        };
        let store_result = match origin {
            SessionOrigin::DeviceLogin => {
                store_login_tokens(&state.settings_file, tokens, &credentials)
            }
            SessionOrigin::PkceLogin => {
                store_pkce_tokens(&state.settings_file, tokens, &credentials)
            }
            SessionOrigin::Import => {
                store_imported_tokens(&state.settings_file, tokens, &credentials)
            }
        };
        let settings = match store_result {
            Ok(settings) => settings,
            Err(message) => {
                self.fail(SoneError::Io(message), cx);
                return;
            }
        };
        configure_client(
            &state.tidal_client,
            &settings,
            state.settings_file.clone(),
            state.privileges.clone(),
        );
        let session = check_session(cx);
        cx.spawn(async move |this, cx| {
            let status = session.await;
            this.update(cx, |this, cx| match status {
                SessionStatus::Invalid => {
                    this.fail_with("TIDAL rejected the new session. Try again.".into(), cx)
                }
                SessionStatus::Active { user_id } => cx.emit(SignedIn {
                    user_id: Some(user_id),
                }),
                SessionStatus::Unknown => cx.emit(SignedIn {
                    user_id: token_user_id,
                }),
            })
            .ok();
        })
        .detach();
    }
}

pub(super) fn ensure_url(uri: &str) -> String {
    if uri.starts_with("http") {
        uri.to_string()
    } else {
        format!("https://{uri}")
    }
}
