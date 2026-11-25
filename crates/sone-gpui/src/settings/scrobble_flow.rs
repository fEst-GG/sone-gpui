use gpui_kit::Context;
use sone_services::scrobble::listenbrainz::ListenBrainzProvider;
use sone_services::scrobble::ScrobbleProvider;
use tidal_client::settings::{LastfmCredentials, ListenBrainzCredentials, Settings};
use tokio::sync::oneshot;

use super::scrobble::{Connection, ConnectionStep, Scrobbler};
use super::{AppSettings, SettingsChanged};
use crate::backend::AppState;
use crate::reports::{NewScrobbler, PlayReports, ReportCommand, ScrobblerOverview};

impl AppSettings {
    pub fn scrobbler_connection(&self, scrobbler: Scrobbler) -> &Connection {
        &self.scrobbler_state.connections[scrobbler.index()]
    }

    pub fn scrobbler_overview(&self) -> &ScrobblerOverview {
        &self.scrobbler_state.overview
    }

    #[cfg(test)]
    pub(crate) fn use_test_endpoints(&mut self, endpoints: super::scrobble::ScrobblerEndpoints) {
        self.scrobbler_state.endpoints = endpoints;
    }

    pub fn reset_scrobbler_connections(&mut self, cx: &mut Context<Self>) {
        for scrobbler in [
            Scrobbler::Lastfm,
            Scrobbler::Librefm,
            Scrobbler::ListenBrainz,
        ] {
            self.begin_attempt(scrobbler);
            self.set_connection(scrobbler, ConnectionStep::Idle, None, cx);
        }
    }

    pub fn refresh_scrobblers(&mut self, cx: &mut Context<Self>) {
        let (reply, overview) = oneshot::channel();
        PlayReports::send(ReportCommand::ListScrobblers(reply), cx);
        cx.spawn(async move |this, cx| {
            let overview = overview.await.ok();
            this.update(cx, |this, cx| {
                if let Some(overview) = overview {
                    this.scrobbler_state.overview = overview;
                }
                cx.emit(SettingsChanged {
                    keys: vec!["scrobble".to_string()],
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn start_scrobbler_connection(&mut self, scrobbler: Scrobbler, cx: &mut Context<Self>) {
        let is_idle = self.scrobbler_connection(scrobbler).step == ConnectionStep::Idle;
        if scrobbler == Scrobbler::ListenBrainz || !is_idle {
            return;
        }
        let Some(endpoint) = self
            .scrobbler_state
            .endpoints
            .audioscrobbler(scrobbler)
            .cloned()
        else {
            let message = format!("{} not configured", scrobbler.display_name());
            self.set_connection(scrobbler, ConnectionStep::Idle, Some(message), cx);
            return;
        };
        self.set_connection(scrobbler, ConnectionStep::Waiting, None, cx);
        let attempt = self.begin_attempt(scrobbler);
        let http = AppState::global(cx).http.clone();
        let token_request = AppState::global(cx).spawn(async move {
            let provider = endpoint.make_provider(&http);
            let token = provider.get_token().await?;
            let url = provider.auth_url_with_token(&token);
            Ok::<_, sone_core::SoneError>((token, url))
        });
        cx.spawn(async move |this, cx| {
            let result = token_request
                .await
                .and_then(|result| result.map_err(|e| e.to_string()));
            this.update(cx, |this, cx| match result {
                _ if !this.is_current(scrobbler, attempt) => {}
                Ok((token, url)) => {
                    cx.open_url(&url);
                    this.set_connection(scrobbler, ConnectionStep::Authorized { token }, None, cx);
                }
                Err(message) => {
                    this.set_connection(scrobbler, ConnectionStep::Idle, Some(message), cx)
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn finish_scrobbler_connection(&mut self, scrobbler: Scrobbler, cx: &mut Context<Self>) {
        let ConnectionStep::Authorized { token } =
            self.scrobbler_connection(scrobbler).step.clone()
        else {
            return;
        };
        let Some(endpoint) = self
            .scrobbler_state
            .endpoints
            .audioscrobbler(scrobbler)
            .cloned()
        else {
            let message = format!("{} not configured", scrobbler.display_name());
            self.set_connection(
                scrobbler,
                ConnectionStep::Authorized { token },
                Some(message),
                cx,
            );
            return;
        };
        self.set_connection(
            scrobbler,
            ConnectionStep::Submitting {
                token: token.clone(),
            },
            None,
            cx,
        );
        let attempt = self.begin_attempt(scrobbler);
        let http = AppState::global(cx).http.clone();
        let session_request = AppState::global(cx).spawn(async move {
            let provider = endpoint.make_provider(&http);
            let (session_key, username) = provider.get_session(&token).await?;
            provider
                .set_session(session_key.clone(), username.clone())
                .await;
            let credentials = LastfmCredentials {
                session_key,
                username,
            };
            Ok::<_, sone_core::SoneError>((provider, credentials))
        });
        cx.spawn(async move |this, cx| {
            let result = session_request
                .await
                .and_then(|result| result.map_err(|e| e.to_string()));
            this.update(cx, |this, cx| match result {
                _ if !this.is_current(scrobbler, attempt) => {}
                Ok((provider, credentials)) => {
                    let edit = move |settings: &mut Settings| match scrobbler {
                        Scrobbler::Librefm => settings.scrobble.librefm = Some(credentials),
                        _ => settings.scrobble.lastfm = Some(credentials),
                    };
                    this.save_scrobbler(scrobbler, attempt, Box::new(provider), edit, cx);
                }
                Err(message) => this.fail_submission(scrobbler, Some(message), cx),
            })
            .ok();
        })
        .detach();
    }

    pub fn connect_listenbrainz(&mut self, token: &str, cx: &mut Context<Self>) {
        let token = token.trim().to_string();
        let scrobbler = Scrobbler::ListenBrainz;
        let is_submitting = matches!(
            self.scrobbler_connection(scrobbler).step,
            ConnectionStep::Submitting { .. }
        );
        if token.is_empty() || is_submitting {
            return;
        }
        self.set_connection(
            scrobbler,
            ConnectionStep::Submitting {
                token: token.clone(),
            },
            None,
            cx,
        );
        let attempt = self.begin_attempt(scrobbler);
        let http = AppState::global(cx).http.clone();
        let base = self.scrobbler_state.endpoints.validation_url.clone();
        let validation = AppState::global(cx).spawn(async move {
            let client = http
                .client()
                .map_err(|e| sone_core::SoneError::ProxyBlocked { reason: e.cause })?;
            let username = ListenBrainzProvider::validate_token_at(&base, &client, &token).await?;
            let provider = ListenBrainzProvider::new(http);
            provider.set_token(token.clone(), username.clone()).await;
            let credentials = ListenBrainzCredentials { token, username };
            Ok::<_, sone_core::SoneError>((provider, credentials))
        });
        cx.spawn(async move |this, cx| {
            let result = validation
                .await
                .and_then(|result| result.map_err(|e| e.to_string()));
            this.update(cx, |this, cx| match result {
                _ if !this.is_current(scrobbler, attempt) => {}
                Ok((provider, credentials)) => {
                    let edit = move |settings: &mut Settings| {
                        settings.scrobble.listenbrainz = Some(credentials)
                    };
                    this.save_scrobbler(scrobbler, attempt, Box::new(provider), edit, cx);
                }
                Err(message) => this.fail_submission(scrobbler, Some(message), cx),
            })
            .ok();
        })
        .detach();
    }

    pub fn disconnect_scrobbler(&mut self, scrobbler: Scrobbler, cx: &mut Context<Self>) {
        self.begin_attempt(scrobbler);
        self.set_connection(scrobbler, ConnectionStep::Idle, None, cx);
        self.persist_then(
            move |settings| scrobbler.clear_credentials(settings),
            move |this, cx| {
                PlayReports::send(ReportCommand::RemoveScrobbler(scrobbler.name().into()), cx);
                this.refresh_scrobblers(cx);
            },
            cx,
        );
    }

    fn save_scrobbler(
        &mut self,
        scrobbler: Scrobbler,
        attempt: u64,
        provider: Box<dyn ScrobbleProvider>,
        edit: impl FnOnce(&mut Settings) + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.persist_or_else(
            edit,
            move |this, cx| {
                if !this.is_current(scrobbler, attempt) {
                    return;
                }
                PlayReports::send(ReportCommand::AddScrobbler(NewScrobbler(provider)), cx);
                this.set_connection(scrobbler, ConnectionStep::Idle, None, cx);
                this.refresh_scrobblers(cx);
            },
            move |this, cx| {
                if this.is_current(scrobbler, attempt) {
                    this.fail_submission(scrobbler, None, cx);
                }
            },
            cx,
        );
    }

    fn fail_submission(
        &mut self,
        scrobbler: Scrobbler,
        message: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let step = match &self.scrobbler_connection(scrobbler).step {
            ConnectionStep::Submitting { token } if scrobbler != Scrobbler::ListenBrainz => {
                ConnectionStep::Authorized {
                    token: token.clone(),
                }
            }
            _ => ConnectionStep::Idle,
        };
        self.set_connection(scrobbler, step, message, cx);
    }

    fn begin_attempt(&mut self, scrobbler: Scrobbler) -> u64 {
        let attempt = &mut self.scrobbler_state.attempts[scrobbler.index()];
        *attempt += 1;
        *attempt
    }

    fn is_current(&self, scrobbler: Scrobbler, attempt: u64) -> bool {
        self.scrobbler_state.attempts[scrobbler.index()] == attempt
    }

    fn set_connection(
        &mut self,
        scrobbler: Scrobbler,
        step: ConnectionStep,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.scrobbler_state.connections[scrobbler.index()] = Connection { step, error };
        cx.emit(SettingsChanged {
            keys: vec![format!("scrobble.{}", scrobbler.name())],
        });
        cx.notify();
    }
}
