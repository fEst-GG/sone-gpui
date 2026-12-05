use std::future::Future;
use std::sync::Arc;

use gpui_kit::App;
use sone_core::SoneError;
use sone_services::streaming_privileges::StreamingPrivileges;
use tidal_client::embedded_config;
use tidal_client::settings::{self, AuthMethod, Settings};
use tidal_client::tidal_api::{AuthTokens, TidalClient};

use crate::backend::AppState;
use crate::offline_device::{self, OfflineDevice};
use crate::settings::SettingsFile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Active { user_id: u64 },
    Invalid,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ClientCredentials {
    pub(super) client_id: String,
    pub(super) client_secret: String,
}

impl ClientCredentials {
    pub(super) fn from_embedded_config() -> Self {
        Self {
            client_id: embedded_config::stream_key_a(),
            client_secret: embedded_config::stream_key_b(),
        }
    }

    pub(super) fn from_embedded_pkce_config() -> Self {
        Self {
            client_id: embedded_config::stream_key_c(),
            client_secret: embedded_config::stream_key_d(),
        }
    }
}

pub(super) fn store_login_tokens(
    file: &SettingsFile,
    tokens: AuthTokens,
    credentials: &ClientCredentials,
) -> Result<Settings, String> {
    store_tokens(file, tokens, credentials, Some(AuthMethod::LoginCode))
}

pub(super) fn store_pkce_tokens(
    file: &SettingsFile,
    tokens: AuthTokens,
    credentials: &ClientCredentials,
) -> Result<Settings, String> {
    store_tokens(file, tokens, credentials, Some(AuthMethod::Pkce))
}

pub(super) fn store_imported_tokens(
    file: &SettingsFile,
    tokens: AuthTokens,
    credentials: &ClientCredentials,
) -> Result<Settings, String> {
    store_tokens(file, tokens, credentials, None)
}

fn store_tokens(
    file: &SettingsFile,
    tokens: AuthTokens,
    credentials: &ClientCredentials,
    auth_method: Option<AuthMethod>,
) -> Result<Settings, String> {
    let credentials = (
        credentials.client_id.clone(),
        credentials.client_secret.clone(),
    );
    file.update(|stored_settings| {
        stored_settings.auth_tokens = Some(tokens);
        if let Some(auth_method) = auth_method {
            stored_settings.auth_method = auth_method;
        }
        if auth_method == Some(AuthMethod::Pkce) {
            stored_settings.legacy_auth_notice_count = 0;
        }
        stored_settings.client_id.clear();
        stored_settings.client_secret.clear();
        if settings::resolve_credentials(stored_settings) != credentials {
            (stored_settings.client_id, stored_settings.client_secret) = credentials;
        }
    })
    .map(|change| change.settings)
}

async fn clear_session(client: &TidalClient, file: &SettingsFile) -> Result<(), String> {
    client.set_tokens(None);
    client.set_country_code("US");
    let _ = std::fs::remove_file(crate::header::resolve_history_path(file.path()));
    let file = file.clone();
    tokio::task::spawn_blocking(move || {
        let result = file.update(|stored_settings| {
            stored_settings.auth_tokens = None;
            stored_settings.last_track_id = None;
            stored_settings.scrobble = Default::default();
        });
        let Err(message) = result else {
            return Ok(());
        };
        log::warn!("[auth] the session was not cleared in place: {message}");
        if file.load().is_ok() {
            return Err(message);
        }
        let backup = file.set_aside()?;
        log::warn!("[auth] the settings file was kept as {backup:?}");
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn sign_out(cx: &mut App) -> impl Future<Output = Result<(), String>> {
    let registration_lock = OfflineDevice::try_global(cx)
        .map(|device| device.read(cx))
        .filter(|device| !device.is_blocked())
        .map(OfflineDevice::registration_lock);
    OfflineDevice::reset_session(cx);
    let state = AppState::global(cx);
    let client = state.tidal_client.clone();
    let collection = state.collection.clone();
    let file = state.settings_file.clone();
    let clear_task = state.spawn(async move {
        if let Some(registration_lock) = registration_lock {
            offline_device::deregister(&client, &registration_lock).await;
        }
        let session_result = clear_session(&client, &file).await;
        if let Err(e) = collection.sign_out().await {
            log::error!("[auth] the library was not cleared: {e}");
        }
        session_result
    });
    async move { clear_task.await.and_then(|result| result) }
}

pub fn clear_library(cx: &mut App) -> impl Future<Output = Result<(), String>> {
    OfflineDevice::reset_session(cx);
    let collection = AppState::global(cx).collection.clone();
    let clear_task = AppState::global(cx)
        .spawn(async move { collection.sign_out().await.map_err(|e| e.to_string()) });
    async move { clear_task.await.and_then(|result| result) }
}

fn store_refreshed_tokens(file: &SettingsFile, tokens: &AuthTokens) {
    let write = || {
        file.update(|stored_settings| {
            stored_settings.auth_tokens = Some(tokens.clone());
        })
    };
    let is_multi_thread = tokio::runtime::Handle::try_current().is_ok_and(|runtime| {
        runtime.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread
    });
    let result = match is_multi_thread {
        true => tokio::task::block_in_place(write),
        false => write(),
    };
    if let Err(message) = result {
        log::warn!("[auth] refreshed tokens were not saved: {message}");
    }
}

pub fn configure_client(
    client: &TidalClient,
    settings: &Settings,
    file: SettingsFile,
    privileges: StreamingPrivileges,
) {
    let (client_id, client_secret) = settings::resolve_credentials(settings);
    client.set_credentials(&client_id, &client_secret);
    client.set_tokens(settings.auth_tokens.clone());
    client.set_token_persist(Arc::new(move |tokens: &AuthTokens| {
        store_refreshed_tokens(&file, tokens);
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
    use super::{
        clear_session, store_imported_tokens, store_login_tokens, store_pkce_tokens,
        store_refreshed_tokens, ClientCredentials,
    };
    use crate::settings::SettingsFile;
    use sone_core::crypto::Crypto;
    use std::fs;
    use std::sync::Arc;
    use tidal_client::settings::{resolve_credentials, AuthMethod, Settings};
    use tidal_client::tidal_api::AuthTokens;

    fn open_file(path: std::path::PathBuf, crypto: Crypto) -> SettingsFile {
        SettingsFile::new(path, Arc::new(crypto)).0
    }

    fn make_credentials() -> ClientCredentials {
        ClientCredentials {
            client_id: "typed-id".into(),
            client_secret: "typed-secret".into(),
        }
    }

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
        let file = open_file(path.clone(), Crypto::for_tests());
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
        file.update(|stored| *stored = existing_settings).unwrap();

        store_login_tokens(&file, make_tokens(), &make_credentials()).unwrap();

        let stored_settings = file.load().unwrap();
        assert_eq!(
            stored_settings.auth_tokens.unwrap().refresh_token,
            "refresh"
        );
        assert_eq!(stored_settings.auth_method, AuthMethod::LoginCode);
        assert_eq!(stored_settings.client_id, "typed-id");
        assert_eq!(stored_settings.client_secret, "typed-secret");
        assert_eq!(stored_settings.volume, 0.25);
        assert_eq!(stored_settings.max_quality, "LOSSLESS");
        assert_eq!(stored_settings.proxy.host, "proxy.example");
        assert_eq!(stored_settings.proxy.port, 3128);
    }

    #[test]
    fn imported_tokens_keep_the_auth_method_and_save_the_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let file = open_file(dir.path().join("settings.json"), Crypto::for_tests());
        file.update(|stored| stored.auth_method = AuthMethod::Pkce)
            .unwrap();

        store_imported_tokens(&file, make_tokens(), &make_credentials()).unwrap();

        let stored_settings = file.load().unwrap();
        assert_eq!(stored_settings.auth_method, AuthMethod::Pkce);
        assert_eq!(stored_settings.client_id, "typed-id");
        assert_eq!(
            stored_settings.auth_tokens.unwrap().refresh_token,
            "refresh"
        );
    }

    #[test]
    fn only_the_credentials_the_login_method_falls_back_to_are_left_out() {
        type TokenWriter =
            fn(&SettingsFile, AuthTokens, &ClientCredentials) -> Result<Settings, String>;
        let code_credentials = ClientCredentials::from_embedded_config();
        let pkce_credentials = ClientCredentials::from_embedded_pkce_config();
        let cases: [(TokenWriter, &ClientCredentials, bool); 4] = [
            (store_login_tokens, &code_credentials, false),
            (store_login_tokens, &pkce_credentials, true),
            (store_pkce_tokens, &pkce_credentials, false),
            (store_pkce_tokens, &code_credentials, true),
        ];
        for (write, credentials, is_kept) in cases {
            let dir = tempfile::tempdir().unwrap();
            let file = open_file(dir.path().join("settings.json"), Crypto::for_tests());

            let settings = write(&file, make_tokens(), credentials).unwrap();

            assert_eq!(!settings.client_id.is_empty(), is_kept);
            assert_eq!(!settings.client_secret.is_empty(), is_kept);
            assert_eq!(
                resolve_credentials(&settings),
                (
                    credentials.client_id.clone(),
                    credentials.client_secret.clone()
                )
            );
        }
    }

    #[test]
    fn login_tokens_start_a_settings_file_when_there_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let file = open_file(path, Crypto::for_tests());

        store_login_tokens(&file, make_tokens(), &make_credentials()).unwrap();

        let stored_settings = file.load().unwrap();
        assert_eq!(stored_settings.auth_tokens.unwrap().user_id, Some(42));
        assert!(stored_settings.report_plays);
    }

    #[test]
    fn an_unreadable_settings_file_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let foreign_bytes = Crypto::for_tests().encrypt(b"{}").unwrap();
        fs::write(&path, &foreign_bytes).unwrap();

        let file = open_file(path.clone(), Crypto::for_tests());

        let result = store_login_tokens(&file, make_tokens(), &make_credentials());

        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), foreign_bytes);
    }

    #[test]
    fn refreshed_tokens_never_replace_an_unreadable_settings_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let foreign_bytes = Crypto::for_tests().encrypt(b"{}").unwrap();
        fs::write(&path, &foreign_bytes).unwrap();

        let file = open_file(path.clone(), Crypto::for_tests());

        store_refreshed_tokens(&file, &make_tokens());

        assert_eq!(fs::read(&path).unwrap(), foreign_bytes);
    }

    #[tokio::test]
    async fn signing_out_drops_the_tokens_but_keeps_the_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let file = open_file(path, Crypto::for_tests());
        let existing_settings = Settings {
            volume: 0.25,
            auth_tokens: Some(make_tokens()),
            last_track_id: Some(7),
            ..Settings::default()
        };
        file.update(|stored| *stored = existing_settings).unwrap();
        let client = tidal_client::tidal_api::TidalClient::new(
            sone_net::proxy_http::ProxiedHttp::blocked("tests send no requests"),
        );
        client.set_tokens(Some(make_tokens()));

        clear_session(&client, &file).await.unwrap();

        assert!(client.tokens().is_none());
        let stored_settings = file.load().unwrap();
        assert!(stored_settings.auth_tokens.is_none());
        assert_eq!(stored_settings.last_track_id, None);
        assert_eq!(stored_settings.volume, 0.25);
    }

    fn make_signed_in_client() -> tidal_client::tidal_api::TidalClient {
        let client = tidal_client::tidal_api::TidalClient::new(
            sone_net::proxy_http::ProxiedHttp::blocked("tests send no requests"),
        );
        client.set_tokens(Some(make_tokens()));
        client
    }

    fn list_names(dir: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn signing_out_sets_an_unreadable_settings_file_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let foreign_bytes = Crypto::for_tests().encrypt(b"{}").unwrap();
        fs::write(&path, &foreign_bytes).unwrap();
        let file = open_file(path.clone(), Crypto::for_tests());
        let client = make_signed_in_client();

        clear_session(&client, &file).await.unwrap();

        assert!(client.tokens().is_none());
        assert!(!path.exists());
        let backups: Vec<_> = list_names(dir.path())
            .into_iter()
            .filter(|name| name.starts_with("settings.json.broken-"))
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(
            fs::read(dir.path().join(&backups[0])).unwrap(),
            foreign_bytes
        );
        assert!(file.load().unwrap().auth_tokens.is_none());
    }

    #[tokio::test]
    async fn signing_out_reports_a_settings_file_that_cannot_be_set_aside() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let foreign_bytes = Crypto::for_tests().encrypt(b"{}").unwrap();
        fs::write(&path, &foreign_bytes).unwrap();
        let file = open_file(path.clone(), Crypto::for_tests());
        fs::write(dir.path().join("settings.json.lock"), b"").unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let client = make_signed_in_client();

        let result = clear_session(&client, &file).await;

        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        assert!(result.unwrap_err().contains("could not be set aside"));
        assert_eq!(fs::read(&path).unwrap(), foreign_bytes);
    }

    #[tokio::test]
    async fn signing_out_keeps_a_readable_settings_file_that_could_not_be_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let file = open_file(path.clone(), Crypto::for_tests());
        file.update(|stored| stored.auth_tokens = Some(make_tokens()))
            .unwrap();
        fs::create_dir(dir.path().join("settings.json.tmp")).unwrap();
        let client = make_signed_in_client();

        let result = clear_session(&client, &file).await;

        assert!(result.is_err());
        assert!(file.load().unwrap().auth_tokens.is_some());
        assert!(!list_names(dir.path())
            .iter()
            .any(|name| name.starts_with("settings.json.broken-")));
    }
}
