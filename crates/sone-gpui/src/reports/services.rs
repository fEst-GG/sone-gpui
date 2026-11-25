use std::path::Path;
use std::sync::Arc;

use sone_net::proxy_http::ProxiedHttp;
use sone_services::discord::{DiscordCommand, DiscordHandle};
use sone_services::scrobble::embedded_lastfm;
use sone_services::scrobble::embedded_librefm;
use sone_services::scrobble::lastfm::AudioscrobblerProvider;
use sone_services::scrobble::librefm::LIBREFM_API_URL;
use sone_services::scrobble::listenbrainz::ListenBrainzProvider;
use sone_services::scrobble::{AuthErrorNotifier, ScrobbleManager};
use sone_services::tidal_report::TidalReporter;
use tidal_client::settings::{LastfmCredentials, Settings};
use tokio::sync::mpsc::UnboundedSender;

use super::outbox::StoreOutbox;
use super::tokens::ClientTokens;
use crate::backend::AppState;

pub enum ReportNotice {
    AuthError(String),
}

pub trait DiscordSink: Send + Sync {
    fn send(&self, command: DiscordCommand);
}

impl DiscordSink for DiscordHandle {
    fn send(&self, command: DiscordCommand) {
        DiscordHandle::send(self, command);
    }
}

pub struct ReportServices {
    pub scrobble: Arc<ScrobbleManager>,
    pub tidal: Arc<TidalReporter>,
    pub discord: Arc<dyn DiscordSink>,
}

struct ChannelNotifier(UnboundedSender<ReportNotice>);

impl AuthErrorNotifier for ChannelNotifier {
    fn notify_auth_error(&self, provider: &str) {
        let _ = self.0.send(ReportNotice::AuthError(provider.to_string()));
    }
}

pub fn build_services(
    settings: &Settings,
    state: &AppState,
    notices: UnboundedSender<ReportNotice>,
) -> ReportServices {
    let config_dir = state
        .settings_path
        .parent()
        .unwrap_or_else(|| Path::new("."));
    let scrobble = ScrobbleManager::new(
        Arc::new(ChannelNotifier(notices)),
        state.crypto.clone(),
        config_dir,
        state.http.clone(),
    );
    let tidal = TidalReporter::new(
        Arc::new(ClientTokens(state.tidal_client.clone())),
        state.runtime_handle(),
        state.crypto.clone(),
        config_dir,
        state.http.clone(),
        settings.report_plays,
    )
    .with_outbox(Arc::new(StoreOutbox::new(state.collection.store().clone())));
    let discord = DiscordHandle::new();
    configure_discord(&discord, settings);
    ReportServices {
        scrobble: Arc::new(scrobble),
        tidal: Arc::new(tidal),
        discord: Arc::new(discord),
    }
}

pub fn configure_discord(discord: &dyn DiscordSink, settings: &Settings) {
    let text = settings.discord_status_text.clone();
    discord.send(DiscordCommand::SetStatusText { text });
    if settings.discord_rpc {
        discord.send(DiscordCommand::Connect);
    }
}

pub async fn register_providers(
    manager: &ScrobbleManager,
    settings: &Settings,
    http: &ProxiedHttp,
) {
    let audioscrobbler = [
        ("lastfm", &settings.scrobble.lastfm),
        ("librefm", &settings.scrobble.librefm),
    ];
    for (name, credentials) in audioscrobbler {
        let Some(credentials) = credentials else {
            continue;
        };
        if let Some(provider) = make_audioscrobbler(name, http) {
            register_audioscrobbler(manager, provider, credentials).await;
        }
    }
    if let Some(credentials) = &settings.scrobble.listenbrainz {
        let provider = ListenBrainzProvider::new(http.clone());
        let (token, username) = (credentials.token.clone(), credentials.username.clone());
        provider.set_token(token, username).await;
        manager.add_provider(Box::new(provider)).await;
    }
}

async fn register_audioscrobbler(
    manager: &ScrobbleManager,
    provider: AudioscrobblerProvider,
    credentials: &LastfmCredentials,
) {
    let (key, username) = (
        credentials.session_key.clone(),
        credentials.username.clone(),
    );
    provider.set_session(key, username).await;
    manager.add_provider(Box::new(provider)).await;
}

fn make_audioscrobbler(name: &'static str, http: &ProxiedHttp) -> Option<AudioscrobblerProvider> {
    let endpoint = AudioscrobblerEndpoint::embedded(name);
    if endpoint.is_none() {
        log::warn!("[reports] {name} has a saved account but this build has no {name} keys");
    }
    endpoint.map(|endpoint| endpoint.make_provider(http))
}

#[derive(Clone)]
pub struct AudioscrobblerEndpoint {
    pub name: &'static str,
    pub api_url: &'static str,
    pub auth_url: &'static str,
    pub key_a: String,
    pub key_b: String,
}

impl AudioscrobblerEndpoint {
    pub fn embedded(name: &str) -> Option<Self> {
        let (name, has_keys, key_a, key_b, api_url, auth_url) = match name {
            "lastfm" => (
                "lastfm",
                embedded_lastfm::has_stream_keys(),
                embedded_lastfm::stream_key_a(),
                embedded_lastfm::stream_key_b(),
                "https://ws.audioscrobbler.com/2.0/",
                "https://www.last.fm/api/auth/",
            ),
            "librefm" => (
                "librefm",
                embedded_librefm::has_stream_keys(),
                embedded_librefm::stream_key_a(),
                embedded_librefm::stream_key_b(),
                LIBREFM_API_URL,
                "https://libre.fm/api/auth/",
            ),
            _ => return None,
        };
        has_keys.then_some(Self {
            name,
            api_url,
            auth_url,
            key_a,
            key_b,
        })
    }

    pub fn make_provider(&self, http: &ProxiedHttp) -> AudioscrobblerProvider {
        AudioscrobblerProvider::new(
            self.name,
            self.api_url,
            self.auth_url,
            self.key_a.clone(),
            self.key_b.clone(),
            http.clone(),
        )
    }
}
