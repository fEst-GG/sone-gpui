use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::App;
use sone_core::crypto::Crypto;
use sone_core::SoneError;
use sone_services::streaming_privileges::StreamingPrivileges;
use tidal_client::settings::{self, AuthMethod, Settings};
use tidal_client::tidal_api::{AuthTokens, TidalClient};

use crate::backend::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Active { user_id: u64 },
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

pub(super) fn store_login_tokens(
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

async fn clear_session(client: &TidalClient, path: &Path, crypto: &Crypto) -> Result<(), String> {
    client.set_tokens(None);
    client.set_country_code("US");
    let _ = std::fs::remove_file(crate::header::resolve_history_path(path));
    update_settings(path, crypto, |stored_settings| {
        stored_settings.auth_tokens = None;
        stored_settings.last_track_id = None;
        stored_settings.scrobble = Default::default();
    })
    .map(|_| ())
}

pub fn sign_out(cx: &mut App) -> impl Future<Output = Result<(), String>> {
    let state = AppState::global(cx);
    let client = state.tidal_client.clone();
    let collection = state.collection.clone();
    let settings_path = state.settings_path.clone();
    let crypto = Arc::clone(&state.crypto);
    let clear_task = state.spawn(async move {
        let session_result = clear_session(&client, &settings_path, &crypto).await;
        if let Err(e) = collection.sign_out().await {
            log::error!("[auth] the library was not cleared: {e}");
        }
        session_result
    });
    async move { clear_task.await.and_then(|result| result) }
}

pub fn clear_library(cx: &mut App) -> impl Future<Output = Result<(), String>> {
    let collection = AppState::global(cx).collection.clone();
    let clear_task = AppState::global(cx)
        .spawn(async move { collection.sign_out().await.map_err(|e| e.to_string()) });
    async move { clear_task.await.and_then(|result| result) }
}

fn store_refreshed_tokens(path: &Path, crypto: &Crypto, tokens: &AuthTokens) {
    if let Err(message) = update_settings(path, crypto, |stored_settings| {
        stored_settings.auth_tokens = Some(tokens.clone());
    }) {
        log::warn!("[auth] refreshed tokens were not saved: {message}");
    }
}

pub fn configure_client(
    client: &TidalClient,
    settings: &Settings,
    settings_path: PathBuf,
    crypto: Arc<Crypto>,
    privileges: StreamingPrivileges,
) {
    let (client_id, client_secret) = settings::resolve_credentials(settings);
    client.set_credentials(&client_id, &client_secret);
    client.set_tokens(settings.auth_tokens.clone());
    client.set_token_persist(Arc::new(move |tokens: &AuthTokens| {
        store_refreshed_tokens(&settings_path, &crypto, tokens);
        privileges.notify_tokens_refreshed();
    }));
}

pub fn check_session(cx: &mut App) -> impl Future<Output = SessionStatus> {
    let state = AppState::global(cx);
    let client = state.tidal_client.clone();
    let privileges = state.privileges.clone();
    let session = state.spawn(async move {
        let user_id = client.get_session_info().await?;
        client.set_user_id(user_id);
        Ok(user_id)
    });
    async move {
        let status = match session.await {
            Ok(Ok(user_id)) => SessionStatus::Active { user_id },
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
        };
        match status {
            SessionStatus::Invalid => privileges.disconnect(),
            SessionStatus::Active { .. } | SessionStatus::Unknown => privileges.connect(),
        }
        status
    }
}

pub(crate) fn is_auth_rejection(error: &SoneError) -> bool {
    matches!(
        error,
        SoneError::NotAuthenticated
            | SoneError::SessionExpired { .. }
            | SoneError::Api {
                status: 400 | 401 | 403,
                ..
            }
    )
}

#[cfg(test)]
mod tests {
    use super::{clear_session, store_login_tokens, store_refreshed_tokens};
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
            issued_at_secs: None,
        }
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
        let existing_settings = Settings {
            volume: 0.25,
            max_quality: "LOSSLESS".into(),
            proxy,
            auth_method: AuthMethod::Pkce,
            client_id: "custom".into(),
            ..Settings::default()
        };
        settings::save(&path, &crypto, &existing_settings).unwrap();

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

    #[tokio::test]
    async fn signing_out_drops_the_tokens_but_keeps_the_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let crypto = Crypto::for_tests();
        let existing_settings = Settings {
            volume: 0.25,
            auth_tokens: Some(make_tokens()),
            last_track_id: Some(7),
            ..Settings::default()
        };
        settings::save(&path, &crypto, &existing_settings).unwrap();
        let client = tidal_client::tidal_api::TidalClient::new(
            sone_net::proxy_http::ProxiedHttp::blocked("tests send no requests"),
        );
        client.set_tokens(Some(make_tokens()));

        clear_session(&client, &path, &crypto).await.unwrap();

        assert!(client.tokens().is_none());
        let stored_settings = settings::load(&path, &crypto).unwrap();
        assert!(stored_settings.auth_tokens.is_none());
        assert_eq!(stored_settings.last_track_id, None);
        assert_eq!(stored_settings.volume, 0.25);
    }
}
