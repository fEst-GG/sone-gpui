use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use reqwest::header::HeaderValue;
use sone_core::sub_status::is_playbackinfo_sub_status;
use sone_core::{now_secs, SoneError};

use super::{AuthTokens, TidalClient, TidalDevice, TokenPersist};

const REFRESH_MARGIN_SECS: u64 = 60;
const EARLY_REFRESH_RETRY: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseUrls {
    pub auth: String,
    pub api_v1: String,
    pub api_v2: String,
    pub openapi: String,
}

impl Default for BaseUrls {
    fn default() -> Self {
        Self {
            auth: "https://auth.tidal.com/v1/oauth2".into(),
            api_v1: "https://api.tidal.com/v1".into(),
            api_v2: "https://api.tidal.com/v2".into(),
            openapi: "https://openapi.tidal.com/v2".into(),
        }
    }
}

#[derive(Default, Clone)]
pub(super) struct Credentials {
    pub(super) client_id: String,
    pub(super) client_secret: String,
}

#[derive(Default, Clone)]
struct SessionTokens {
    generation: u64,
    tokens: Option<AuthTokens>,
}

struct RefreshFailure {
    failed_at: Instant,
    error: SoneError,
}

pub(super) struct Session {
    tokens: RwLock<SessionTokens>,
    token_write: Mutex<()>,
    refresh: tokio::sync::Mutex<Option<RefreshFailure>>,
    persist: RwLock<Option<TokenPersist>>,
    credentials: RwLock<Credentials>,
    country_code: RwLock<String>,
    session_id: RwLock<Option<String>>,
    device: RwLock<Option<TidalDevice>>,
    client_unique_key: RwLock<String>,
}

impl Session {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            tokens: RwLock::default(),
            token_write: Mutex::default(),
            refresh: tokio::sync::Mutex::default(),
            persist: RwLock::default(),
            credentials: RwLock::default(),
            country_code: RwLock::new("US".into()),
            session_id: RwLock::default(),
            device: RwLock::default(),
            client_unique_key: RwLock::default(),
        })
    }

    fn edit_tokens(&self, edit: impl FnOnce(&mut SessionTokens) -> bool) -> bool {
        // Held through the persist callback, so a sign-out cannot slip between
        // the memory and the settings file and be undone by it.
        let _write = self.token_write.lock().unwrap_or_else(|e| e.into_inner());
        let mut session_tokens = read(&self.tokens);
        let is_persisted = edit(&mut session_tokens);
        write(&self.tokens, session_tokens.clone());
        if let (true, Some(tokens), Some(persist)) =
            (is_persisted, &session_tokens.tokens, read(&self.persist))
        {
            persist(tokens);
        }
        is_persisted
    }
}

pub(super) async fn check_status(response: reqwest::Response) -> Result<String, SoneError> {
    let status = response.status();
    let body = response.text().await;
    if !status.is_success() {
        return Err(SoneError::Api {
            status: status.as_u16(),
            body: body.unwrap_or_default(),
        });
    }
    Ok(body?)
}

fn make_idempotency_key() -> String {
    let random_word = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", random_word(), random_word())
}

fn read<T: Clone>(lock: &RwLock<T>) -> T {
    lock.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn write<T>(lock: &RwLock<T>, value: T) {
    *lock.write().unwrap_or_else(|e| e.into_inner()) = value;
}

impl AuthTokens {
    fn expires_within(&self, margin_secs: u64) -> bool {
        self.issued_at_secs
            .is_some_and(|issued_at| now_secs() + margin_secs >= issued_at + self.expires_in)
    }
}

impl TidalClient {
    pub fn tokens(&self) -> Option<AuthTokens> {
        read(&self.session.tokens).tokens
    }

    pub fn session_id(&self) -> Option<String> {
        read(&self.session.session_id)
    }

    pub(super) fn set_session_id(&self, session_id: Option<String>) {
        write(&self.session.session_id, session_id);
    }

    pub fn session_device(&self) -> Option<TidalDevice> {
        read(&self.session.device)
    }

    pub(super) fn set_session_device(&self, device: Option<TidalDevice>) {
        write(&self.session.device, device);
    }

    pub fn client_unique_key(&self) -> String {
        read(&self.session.client_unique_key)
    }

    pub fn set_client_unique_key(&self, client_unique_key: &str) {
        write(
            &self.session.client_unique_key,
            client_unique_key.to_string(),
        );
    }

    pub fn set_tokens(&self, tokens: Option<AuthTokens>) {
        if tokens.is_none() {
            self.set_session_id(None);
            self.set_session_device(None);
        }
        self.session.edit_tokens(|session_tokens| {
            session_tokens.generation += 1;
            session_tokens.tokens = tokens;
            false
        });
    }

    pub fn set_user_id(&self, user_id: u64) {
        self.session
            .edit_tokens(|session_tokens| match session_tokens.tokens.as_mut() {
                Some(tokens) if tokens.user_id != Some(user_id) => {
                    tokens.user_id = Some(user_id);
                    true
                }
                _ => false,
            });
    }

    pub fn user_id(&self) -> Option<u64> {
        self.tokens().and_then(|tokens| tokens.user_id)
    }

    pub fn country_code(&self) -> String {
        read(&self.session.country_code)
    }

    pub fn set_country_code(&self, country_code: &str) {
        write(&self.session.country_code, country_code.to_string());
    }

    pub fn set_credentials(&self, client_id: &str, client_secret: &str) {
        write(
            &self.session.credentials,
            Credentials {
                client_id: client_id.to_string(),
                client_secret: client_secret.to_string(),
            },
        );
    }

    pub fn client_id(&self) -> String {
        read(&self.session.credentials).client_id
    }

    pub fn has_client_secret(&self) -> bool {
        !read(&self.session.credentials).client_secret.is_empty()
    }

    pub(super) fn credentials(&self) -> Credentials {
        read(&self.session.credentials)
    }

    pub fn set_token_persist(&self, persist: TokenPersist) {
        write(&self.session.persist, Some(persist));
    }

    fn store_refreshed_tokens(
        &self,
        generation: u64,
        refreshed_tokens: AuthTokens,
    ) -> Result<AuthTokens, SoneError> {
        let is_stored = self.session.edit_tokens(|session_tokens| {
            let is_same_session = session_tokens.generation == generation;
            if let (true, Some(tokens)) = (is_same_session, session_tokens.tokens.as_mut()) {
                let user_id = refreshed_tokens.user_id.or(tokens.user_id);
                *tokens = AuthTokens {
                    user_id,
                    ..refreshed_tokens
                };
            }
            is_same_session
        });
        match self.tokens() {
            Some(tokens) if is_stored => Ok(tokens),
            _ => Err(SoneError::NotAuthenticated),
        }
    }

    pub async fn refresh_token(&self) -> Result<AuthTokens, SoneError> {
        let generation = read(&self.session.tokens).generation;
        self.refresh_unless(generation, Instant::now(), |_| false)
            .await
    }

    async fn refresh_unless(
        &self,
        generation: u64,
        failure_cutoff: Instant,
        is_current: impl Fn(&AuthTokens) -> bool + Send + 'static,
    ) -> Result<AuthTokens, SoneError> {
        let client = self.clone();
        // A dropped caller must not abort the refresh halfway: the server may
        // already have retired the refresh token it answers with a new one.
        tokio::spawn(async move {
            let mut last_failure = client.session.refresh.lock().await;
            let session_tokens = read(&client.session.tokens);
            let tokens = session_tokens
                .tokens
                .filter(|_| session_tokens.generation == generation)
                .ok_or(SoneError::NotAuthenticated)?;
            if is_current(&tokens) {
                return Ok(tokens);
            }
            if let Some(failure) = last_failure
                .as_ref()
                .filter(|f| f.failed_at >= failure_cutoff)
            {
                return Err(failure.error.clone());
            }
            match client.request_token_refresh(&tokens).await {
                Ok(refreshed_tokens) => {
                    *last_failure = None;
                    client.store_refreshed_tokens(generation, refreshed_tokens)
                }
                Err(error) => {
                    *last_failure = Some(RefreshFailure {
                        failed_at: Instant::now(),
                        error: error.clone(),
                    });
                    Err(error)
                }
            }
        })
        .await
        .map_err(|e| SoneError::Network(e.to_string()))?
        .map_err(|e| match e {
            // The request waiting for this refresh was never sent.
            SoneError::Interrupted(message) => SoneError::Network(message),
            other => other,
        })
    }

    async fn obtain_access_token(&self) -> Result<(u64, String), SoneError> {
        let session_tokens = read(&self.session.tokens);
        let generation = session_tokens.generation;
        let tokens = session_tokens.tokens.ok_or(SoneError::NotAuthenticated)?;
        if !tokens.expires_within(REFRESH_MARGIN_SECS) {
            return Ok((generation, tokens.access_token));
        }
        let is_usable = !tokens.expires_within(0);
        let now = Instant::now();
        let failure_cutoff = if is_usable {
            now.checked_sub(EARLY_REFRESH_RETRY).unwrap_or(now)
        } else {
            now
        };
        let refresh = self.refresh_unless(generation, failure_cutoff, |current| {
            !current.expires_within(REFRESH_MARGIN_SECS)
        });
        match refresh.await {
            Ok(refreshed_tokens) => Ok((generation, refreshed_tokens.access_token)),
            Err(e) if is_usable => {
                log::warn!("[auth] early token refresh failed: {}", e.log_safe());
                Ok((generation, tokens.access_token))
            }
            Err(e) => Err(e),
        }
    }

    async fn replace_rejected_token(
        &self,
        generation: u64,
        rejected_token: &str,
    ) -> Result<String, SoneError> {
        let rejected_token = rejected_token.to_string();
        self.refresh_unless(generation, Instant::now(), move |current| {
            current.access_token != rejected_token
        })
        .await
        .map(|tokens| tokens.access_token)
    }

    async fn send_with_token(
        &self,
        build: &impl Fn(&reqwest::Client) -> reqwest::RequestBuilder,
        access_token: &str,
        idempotency_key: &str,
    ) -> Result<reqwest::Response, SoneError> {
        let (generation, client) = self.client_at()?;
        let mut request = build(&client).bearer_auth(access_token).build()?;
        let is_openapi_write = *request.method() != reqwest::Method::GET
            && request.url().as_str().starts_with(&self.base_urls.openapi);
        if let (true, Ok(value)) = (is_openapi_write, HeaderValue::from_str(idempotency_key)) {
            request.headers_mut().insert("Idempotency-Key", value);
        }
        let request = reqwest::RequestBuilder::from_parts(client, request);
        self.send(generation, request).await
    }

    pub(super) async fn execute(
        &self,
        build: impl Fn(&reqwest::Client) -> reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, SoneError> {
        let (generation, access_token) = self.obtain_access_token().await?;
        let idempotency_key = make_idempotency_key();
        let response = self
            .send_with_token(&build, &access_token, &idempotency_key)
            .await?;
        if response.status() != reqwest::StatusCode::UNAUTHORIZED {
            return Ok(response);
        }
        let body = response.text().await.unwrap_or_default();
        if is_playbackinfo_sub_status(&body) {
            log::warn!("[execute] 401 with a playbackinfo sub-status, not refreshing");
            return Err(SoneError::Api { status: 401, body });
        }
        let access_token = self
            .replace_rejected_token(generation, &access_token)
            .await?;
        self.send_with_token(&build, &access_token, &idempotency_key)
            .await
    }
}

#[cfg(test)]
mod tests;
