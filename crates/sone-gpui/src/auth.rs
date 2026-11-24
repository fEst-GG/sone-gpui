use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Icon, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_core::crypto::Crypto;
use sone_core::SoneError;
use tidal_client::embedded_config;
use tidal_client::settings::{self, AuthMethod, Settings};
use tidal_client::tidal_api::{AuthTokens, TidalClient};

use crate::appearance::{DerivedTheme, TypeRole};
use crate::backend::AppState;

const RED_200: u32 = 0xffc9c9;
const RED_300: u32 = 0xffa2a2;
const RED_400: u32 = 0xff6467;
const RED_700: u32 = 0xc10007;
const RED_900: u32 = 0x82181a;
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
                SessionStatus::Active | SessionStatus::Unknown => cx.emit(SignedIn),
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

    fn render_idle(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        div()
            .child(
                div()
                    .mb_6()
                    .text_size(px(18.))
                    .line_height(px(28.))
                    .font_weight(TypeRole::BodyLarge.weight())
                    .text_color(theme.text_muted)
                    .child("Connect your TIDAL account"),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .id("login-error")
                        .mb_6()
                        .p_4()
                        .rounded_lg()
                        .border_1()
                        .border_color(rgb(RED_700).alpha(0.5))
                        .bg(rgb(RED_900).alpha(0.3))
                        .text_color(rgb(RED_400))
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .font_weight(TypeRole::BodyMedium.weight())
                        .text_left()
                        .child(error)
                        .child(
                            div()
                                .id("dismiss-error")
                                .mt_2()
                                .w_full()
                                .text_center()
                                .underline()
                                .font_weight(TypeRole::LabelLarge.weight())
                                .text_color(rgb(RED_300))
                                .hover(|style| style.text_color(rgb(RED_200)))
                                .cursor_pointer()
                                .child("Dismiss")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.error = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(match self.step {
                Step::CodeRequest => {
                    render_status_row("Starting device authorization...", px(24.), theme).py_6()
                }
                _ => div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .mb_5()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .font_weight(TypeRole::BodySmall.weight())
                            .text_color(theme.text_faint)
                            .child("Get a 6-character code and enter it on link.tidal.com."),
                    )
                    .child(
                        render_primary_button("get-login-code", "Get Login Code", theme)
                            .on_click(cx.listener(|this, _, _, cx| this.start_login_code(cx))),
                    )
                    .child(div().mt_3().h(px(18.))),
            })
    }

    fn render_device_pending(
        &self,
        user_code: SharedString,
        verification_uri: SharedString,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let mono_font = cx.theme().mono_font_family.clone();
        let uri_to_open = verification_uri.clone();
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .text_left()
                    .bg(theme.bg_overlay)
                    .rounded_xl()
                    .p_6()
                    .border_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .mb_4()
                            .text_size(px(14.))
                            .font_weight(TypeRole::BodyMedium.weight())
                            .text_color(theme.text_muted)
                            .child("Enter this code:"),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .gap(px(10.8))
                            .py_3()
                            .font_family(mono_font)
                            .text_size(px(36.))
                            .line_height(px(40.))
                            .font_weight(TypeRole::DisplaySmall.emphasized_weight())
                            .text_color(theme.text_primary)
                            .children(user_code.chars().map(|c| div().child(c.to_string()))),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .mt_2()
                            .mb_4()
                            .text_size(px(13.))
                            .font_weight(TypeRole::BodySmall.weight())
                            .text_color(theme.text_faint)
                            .child(verification_uri.clone()),
                    )
                    .child(
                        div()
                            .id("open-verification-uri")
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .px_4()
                            .py(px(10.))
                            .rounded_full()
                            .bg(theme.hl_med)
                            .hover(|style| style.bg(theme.bg_inset))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .font_weight(TypeRole::LabelLarge.weight())
                            .text_color(theme.text_primary)
                            .child(
                                svg()
                                    .path("icons/external-link.svg")
                                    .size(px(14.))
                                    .text_color(theme.text_primary),
                            )
                            .child(format!("Open {verification_uri}"))
                            .on_click(move |_, _, cx| cx.open_url(&uri_to_open)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .text_color(theme.text_faint)
                    .child(
                        Spinner::new()
                            .icon(Icon::default().path("icons/loader-circle.svg"))
                            .ease(linear)
                            .color(theme.text_faint.into())
                            .with_size(px(16.)),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(TypeRole::BodyMedium.weight())
                            .child("Waiting for authorization..."),
                    ),
            )
            .child(
                div()
                    .id("cancel-login")
                    .text_size(px(12.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .text_color(theme.text_faint)
                    .hover(|style| style.text_color(theme.text_muted))
                    .cursor_pointer()
                    .child("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
            )
    }
}

impl Render for Login {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let body = match &self.step {
            Step::Idle | Step::CodeRequest => self.render_idle(&theme, cx),
            Step::DevicePending {
                user_code,
                verification_uri,
            } => {
                self.render_device_pending(user_code.clone(), verification_uri.clone(), &theme, cx)
            }
            Step::TokenExchange => {
                render_status_row("Loading your library...", px(32.), &theme).py_8()
            }
        };

        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.bg_base)
            .child(
                div()
                    .id("login-card")
                    .w_full()
                    .max_w(px(512.))
                    .mx_4()
                    .p_10()
                    .rounded_2xl()
                    .shadow_2xl()
                    .border_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_surface.alpha(0.6))
                    .text_center()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .mb_6()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path("icons/sone-logo.svg")
                                    .w(px(40.))
                                    .h(px(48.))
                                    .text_color(theme.accent),
                            )
                            .child(
                                div()
                                    .text_size(px(36.))
                                    .line_height(px(40.))
                                    .font_weight(TypeRole::DisplaySmall.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .child("ONE"),
                            ),
                    )
                    .child(body),
            )
    }
}

fn render_primary_button(
    id: &'static str,
    label: impl Into<SharedString>,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let accent = theme.accent;
    div()
        .id(id)
        .w_full()
        .px_6()
        .py(px(14.))
        .rounded_full()
        .bg(accent)
        .shadow_xl()
        .hover(|style| style.opacity(0.92))
        .cursor_pointer()
        .text_size(px(16.))
        .line_height(px(24.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .text_color(theme.on_accent)
        .child(label.into())
}

fn render_status_row(text: &'static str, spinner_size: Pixels, theme: &DerivedTheme) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_4()
        .child(
            Spinner::new()
                .icon(Icon::default().path("icons/loader-circle.svg"))
                .ease(linear)
                .color(theme.accent.into())
                .with_size(spinner_size),
        )
        .child(
            div()
                .text_size(px(14.))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_muted)
                .child(text),
        )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Active,
    Invalid,
    Unknown,
}

fn update_settings(
    path: &Path,
    crypto: &Crypto,
    edit: impl FnOnce(&mut Settings),
) -> Result<Settings, String> {
    let mut stored_settings = match settings::load(path, crypto) {
        Some(stored_settings) => stored_settings,
        None if !path.exists() => Settings::default(),
        None => {
            return Err(format!(
                "{} could not be read, so it was not written over.",
                path.display()
            ))
        }
    };
    edit(&mut stored_settings);
    settings::save(path, crypto, &stored_settings).map_err(|e| e.to_string())?;
    Ok(stored_settings)
}

fn store_login_tokens(
    path: &Path,
    crypto: &Crypto,
    tokens: AuthTokens,
) -> Result<Settings, String> {
    update_settings(path, crypto, |stored_settings| {
        stored_settings.auth_tokens = Some(tokens);
        stored_settings.auth_method = AuthMethod::LoginCode;
        stored_settings.client_id = String::new();
        stored_settings.client_secret = String::new();
    })
}

fn store_refreshed_tokens(path: &Path, crypto: &Crypto, tokens: &AuthTokens) {
    if let Err(message) = update_settings(path, crypto, |stored_settings| {
        stored_settings.auth_tokens = Some(tokens.clone());
    }) {
        log::warn!("[auth] refreshed tokens were not saved: {message}");
    }
}

pub fn configure_client(
    client: &mut TidalClient,
    settings: &Settings,
    settings_path: PathBuf,
    crypto: Arc<Crypto>,
) {
    let (client_id, client_secret) = settings::resolve_credentials(settings);
    client.set_credentials(&client_id, &client_secret);
    client.tokens = settings.auth_tokens.clone();
    client.set_token_persist(Arc::new(move |tokens: &AuthTokens| {
        store_refreshed_tokens(&settings_path, &crypto, tokens);
    }));
}

pub fn check_session(cx: &mut App) -> impl Future<Output = SessionStatus> {
    let state = AppState::global(cx);
    let client = state.tidal_client.clone();
    let settings_path = state.settings_path.clone();
    let crypto = Arc::clone(&state.crypto);
    let session = state.spawn(async move {
        let mut client = client.lock().await;
        let user_id = client.get_session_info().await?;
        if let Some(tokens) = client.tokens.as_mut().filter(|t| t.user_id.is_none()) {
            tokens.user_id = Some(user_id);
            store_refreshed_tokens(&settings_path, &crypto, tokens);
        }
        Ok(())
    });
    async move {
        match session.await {
            Ok(Ok(())) => SessionStatus::Active,
            Ok(Err(e)) if is_auth_rejection(&e) => {
                log::warn!("[auth] the saved session was rejected: {e}");
                SessionStatus::Invalid
            }
            Ok(Err(e)) => {
                log::warn!("[auth] session info failed, keeping the default country: {e}");
                SessionStatus::Unknown
            }
            Err(message) => {
                log::warn!("[auth] session check did not finish: {message}");
                SessionStatus::Unknown
            }
        }
    }
}

fn is_auth_rejection(error: &SoneError) -> bool {
    matches!(
        error,
        SoneError::NotAuthenticated
            | SoneError::Api {
                status: 400 | 401 | 403,
                ..
            }
    )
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
    use super::{ensure_url, store_login_tokens, store_refreshed_tokens};
    use sone_core::crypto::Crypto;
    use std::fs;
    use tidal_client::settings::{self, AuthMethod, Settings};
    use tidal_client::tidal_api::AuthTokens;

    fn make_tokens() -> AuthTokens {
        AuthTokens {
            access_token: "access".into(),
            refresh_token: "refresh".into(),
            expires_in: 3600,
            token_type: "Bearer".into(),
            user_id: Some(42),
        }
    }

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

    #[test]
    fn login_tokens_are_saved_without_dropping_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let crypto = Crypto::for_tests();
        let proxy = sone_net::ProxySettings {
            enabled: true,
            host: "proxy.example".into(),
            port: 3128,
            ..Default::default()
        };
        let existing = Settings {
            volume: 0.25,
            max_quality: "LOSSLESS".into(),
            proxy,
            auth_method: AuthMethod::Pkce,
            client_id: "custom".into(),
            ..Settings::default()
        };
        settings::save(&path, &crypto, &existing).unwrap();

        store_login_tokens(&path, &crypto, make_tokens()).unwrap();

        let stored_settings = settings::load(&path, &crypto).unwrap();
        assert_eq!(
            stored_settings.auth_tokens.unwrap().refresh_token,
            "refresh"
        );
        assert_eq!(stored_settings.auth_method, AuthMethod::LoginCode);
        assert_eq!(stored_settings.client_id, "");
        assert_eq!(stored_settings.volume, 0.25);
        assert_eq!(stored_settings.max_quality, "LOSSLESS");
        assert_eq!(stored_settings.proxy.host, "proxy.example");
        assert_eq!(stored_settings.proxy.port, 3128);
    }

    #[test]
    fn login_tokens_start_a_settings_file_when_there_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let crypto = Crypto::for_tests();

        store_login_tokens(&path, &crypto, make_tokens()).unwrap();

        let stored_settings = settings::load(&path, &crypto).unwrap();
        assert_eq!(stored_settings.auth_tokens.unwrap().user_id, Some(42));
        assert!(stored_settings.report_plays);
    }

    #[test]
    fn an_unreadable_settings_file_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let foreign_bytes = Crypto::for_tests().encrypt(b"{}").unwrap();
        fs::write(&path, &foreign_bytes).unwrap();

        let result = store_login_tokens(&path, &Crypto::for_tests(), make_tokens());

        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), foreign_bytes);
    }

    #[test]
    fn refreshed_tokens_never_replace_an_unreadable_settings_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let foreign_bytes = Crypto::for_tests().encrypt(b"{}").unwrap();
        fs::write(&path, &foreign_bytes).unwrap();

        store_refreshed_tokens(&path, &Crypto::for_tests(), &make_tokens());

        assert_eq!(fs::read(&path).unwrap(), foreign_bytes);
    }
}
