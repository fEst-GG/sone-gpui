use std::fs;
use std::path::Path;

use rand::RngExt;
use serde::{Deserialize, Serialize};
use sone_core::crypto::Crypto;
use sone_core::SoneError;
use sone_net::ProxySettings;

mod motion;

pub use motion::{MotionCharacter, MotionSettings};

use crate::embedded_config;
use crate::tidal_api::AuthTokens;

pub mod defaults {
    pub fn yes() -> bool {
        true
    }
    pub fn volume() -> f32 {
        1.0
    }
    pub fn mcp_enabled() -> bool {
        false
    }
    pub fn mcp_port() -> u16 {
        5577
    }
    pub fn overlay_enabled() -> bool {
        false
    }
    pub fn overlay_port() -> u16 {
        5578
    }
    pub fn overlay_host() -> String {
        "127.0.0.1".to_string()
    }
    pub fn max_quality() -> String {
        "HI_RES_LOSSLESS".to_string()
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct LastfmCredentials {
    pub session_key: String,
    pub username: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ListenBrainzCredentials {
    pub token: String,
    pub username: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ScrobbleSettings {
    pub lastfm: Option<LastfmCredentials>,
    pub librefm: Option<LastfmCredentials>,
    pub listenbrainz: Option<ListenBrainzCredentials>,
}

/// Tracks which embedded credential pair the saved tokens belong to,
/// so refresh-token requests use the matching client_id/secret.
/// Only relevant when the user has not provided custom credentials.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AuthMethod {
    #[default]
    LoginCode,
    Pkce,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Settings {
    pub auth_tokens: Option<AuthTokens>,
    #[serde(default = "defaults::volume")]
    pub volume: f32,
    pub last_track_id: Option<u64>,
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
    /// Which embedded credential pair to use for refresh when `client_id`
    /// is empty. Defaults to the login code pair for backward compatibility with
    /// existing installations.
    #[serde(default)]
    pub auth_method: AuthMethod,
    #[serde(default)]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub decorations: bool,
    /// One-shot flag: was the user migrated from native chrome to the
    /// custom title bar? `false` (or missing) on existing installations
    /// triggers a silent flip of `decorations` to `false` at startup.
    #[serde(default)]
    pub titlebar_migration_v1: bool,
    #[serde(default)]
    pub volume_normalization: bool,
    #[serde(default)]
    pub exclusive_mode: bool,
    #[serde(default)]
    pub exclusive_device: Option<String>,
    #[serde(default)]
    pub bit_perfect: bool,
    #[serde(default)]
    pub dac_pre_roll_millis: u32,
    #[serde(default = "defaults::yes")]
    pub gapless: bool,
    #[serde(default = "defaults::max_quality")]
    pub max_quality: String,
    #[serde(default)]
    pub scrobble: ScrobbleSettings,
    #[serde(default)]
    pub proxy: ProxySettings,
    #[serde(default = "defaults::yes")]
    pub discord_rpc: bool,
    #[serde(default)]
    pub discord_status_text: String,
    /// How many times we've shown the "legacy sign-in" notice to users still
    /// on the device-code (login code) auth method. Caps at 5; never resets.
    #[serde(default)]
    pub legacy_auth_notice_count: u8,
    #[serde(default = "defaults::mcp_enabled")]
    pub mcp_enabled: bool,
    #[serde(default = "defaults::mcp_port")]
    pub mcp_port: u16,
    /// Persistent UUID token for the MCP URL path. Empty string means
    /// "not yet generated" — bootstrap will populate and save on first run.
    #[serde(default)]
    pub mcp_token: String,
    #[serde(default = "defaults::overlay_enabled")]
    pub overlay_enabled: bool,
    #[serde(default = "defaults::overlay_port")]
    pub overlay_port: u16,
    #[serde(default = "defaults::overlay_host")]
    pub overlay_host: String,
    /// Report plays to TIDAL (Recently Played). On by default; disable in
    /// Settings.
    #[serde(default = "defaults::yes")]
    pub report_plays: bool,
    #[serde(default = "defaults::yes")]
    pub extra_lyrics_sources: bool,
    #[serde(default)]
    pub unofficial_lyrics_sources: bool,
    #[serde(default)]
    pub client_unique_key: String,
    #[serde(default = "defaults::yes")]
    pub offline_device_registration: bool,
    #[serde(default)]
    pub motion: MotionSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auth_tokens: None,
            volume: 1.0,
            last_track_id: None,
            client_id: String::new(),
            client_secret: String::new(),
            auth_method: AuthMethod::default(),
            minimize_to_tray: false,
            decorations: false,
            titlebar_migration_v1: true,
            volume_normalization: false,
            exclusive_mode: false,
            exclusive_device: None,
            bit_perfect: false,
            dac_pre_roll_millis: 0,
            gapless: true,
            max_quality: "HI_RES_LOSSLESS".to_string(),
            scrobble: Default::default(),
            proxy: Default::default(),
            discord_rpc: true,
            discord_status_text: String::new(),
            legacy_auth_notice_count: 0,
            mcp_enabled: false,
            mcp_port: 5577,
            mcp_token: String::new(),
            overlay_enabled: false,
            overlay_port: 5578,
            overlay_host: "127.0.0.1".to_string(),
            report_plays: true,
            extra_lyrics_sources: true,
            unofficial_lyrics_sources: false,
            client_unique_key: String::new(),
            offline_device_registration: true,
            motion: MotionSettings::default(),
        }
    }
}

pub fn generate_client_unique_key() -> String {
    let mut bytes = rand::rng().random::<[u8; 16]>();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "SONE_{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// Resolve credentials from saved settings, falling back to embedded defaults
/// matching the saved auth_method (login code → device-code pair, PKCE → PKCE pair).
pub fn resolve_credentials(settings: &Settings) -> (String, String) {
    if !settings.client_id.is_empty() {
        return (settings.client_id.clone(), settings.client_secret.clone());
    }
    match settings.auth_method {
        AuthMethod::Pkce if embedded_config::has_pkce_keys() => (
            embedded_config::stream_key_c(),
            embedded_config::stream_key_d(),
        ),
        _ => (
            embedded_config::stream_key_a(),
            embedded_config::stream_key_b(),
        ),
    }
}

pub fn load(path: &Path, crypto: &Crypto) -> Option<Settings> {
    let data = fs::read(path).ok()?;
    let plain = crypto.decrypt(&data).ok()?;
    let text = String::from_utf8(plain).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save(path: &Path, crypto: &Crypto, settings: &Settings) -> Result<(), SoneError> {
    let json = serde_json::to_string_pretty(settings)?;
    let encrypted = crypto.encrypt(json.as_bytes())?;
    fs::write(path, encrypted)?;
    Ok(())
}

/// Write refreshed tokens back into the stored settings. Called from every
/// refresh, including the automatic one after a 401 — without it the stored
/// access token stays stale and each launch burns a 401 before the first
/// request succeeds.
pub fn persist_auth_tokens(path: &Path, crypto: &Crypto, tokens: &AuthTokens) {
    let mut settings = fs::read(path)
        .ok()
        .and_then(|data| crypto.decrypt(&data).ok())
        .and_then(|plain| serde_json::from_slice::<Settings>(&plain).ok())
        .unwrap_or_default();
    settings.auth_tokens = Some(tokens.clone());

    let write = || -> Result<(), SoneError> {
        let json = serde_json::to_string_pretty(&settings)?;
        let encrypted = crypto.encrypt(json.as_bytes())?;
        fs::write(path, encrypted)?;
        Ok(())
    };
    if let Err(e) = write() {
        log::warn!("Failed to persist refreshed auth tokens: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::{generate_client_unique_key, Settings};

    #[test]
    fn offline_device_registration_defaults_on_for_old_configs() {
        assert!(Settings::default().offline_device_registration);
        let upgraded_settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(upgraded_settings.offline_device_registration);
    }

    #[test]
    fn a_client_unique_key_is_a_random_version_4_uuid_after_the_app_name() {
        let first = generate_client_unique_key();
        let second = generate_client_unique_key();

        assert_ne!(first, second);
        let uuid = first.strip_prefix("SONE_").unwrap();
        let groups: Vec<usize> = uuid.split('-').map(str::len).collect();
        assert_eq!(groups, [8, 4, 4, 4, 12]);
        assert_eq!(&uuid[14..15], "4");
        assert!("89ab".contains(&uuid[19..20]), "{uuid}");
        assert!(uuid
            .chars()
            .all(|c| c == '-' || c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }

    // Play reporting ships on. Existing configs predate the field, so the serde
    // default is what governs upgrades — not just Settings::default().
    #[test]
    fn report_plays_defaults_on() {
        assert!(Settings::default().report_plays);
        let upgraded: Settings = serde_json::from_str("{}").unwrap();
        assert!(upgraded.report_plays);
    }

    #[test]
    fn extra_lyrics_sources_default_on_for_old_configs() {
        assert!(Settings::default().extra_lyrics_sources);
        let upgraded: Settings = serde_json::from_str("{}").unwrap();
        assert!(upgraded.extra_lyrics_sources);
    }

    #[test]
    fn unofficial_lyrics_sources_default_off_for_old_configs() {
        assert!(!Settings::default().unofficial_lyrics_sources);
        let upgraded: Settings = serde_json::from_str("{}").unwrap();
        assert!(!upgraded.unofficial_lyrics_sources);
    }
}
