use sone_services::scrobble::listenbrainz::API_BASE;
use tidal_client::settings::Settings;

use crate::reports::{AudioscrobblerEndpoint, ScrobblerOverview};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scrobbler {
    Lastfm,
    Librefm,
    ListenBrainz,
}

impl Scrobbler {
    pub fn name(self) -> &'static str {
        match self {
            Self::Lastfm => "lastfm",
            Self::Librefm => "librefm",
            Self::ListenBrainz => "listenbrainz",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Lastfm => "Last.fm",
            Self::Librefm => "Libre.fm",
            Self::ListenBrainz => "ListenBrainz",
        }
    }

    pub(super) fn index(self) -> usize {
        self as usize
    }

    pub(super) fn clear_credentials(self, settings: &mut Settings) {
        match self {
            Self::Lastfm => settings.scrobble.lastfm = None,
            Self::Librefm => settings.scrobble.librefm = None,
            Self::ListenBrainz => settings.scrobble.listenbrainz = None,
        }
    }
}

#[derive(Clone, PartialEq, Default)]
pub enum ConnectionStep {
    #[default]
    Idle,
    Waiting,
    Authorized {
        token: String,
    },
    Submitting {
        token: String,
    },
}

impl std::fmt::Debug for ConnectionStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Idle => f.write_str("Idle"),
            Self::Waiting => f.write_str("Waiting"),
            Self::Authorized { .. } => f.write_str("Authorized"),
            Self::Submitting { .. } => f.write_str("Submitting"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Connection {
    pub step: ConnectionStep,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct ScrobblerEndpoints {
    pub lastfm: Option<AudioscrobblerEndpoint>,
    pub librefm: Option<AudioscrobblerEndpoint>,
    pub validation_url: String,
}

impl Default for ScrobblerEndpoints {
    fn default() -> Self {
        Self {
            lastfm: AudioscrobblerEndpoint::embedded("lastfm"),
            librefm: AudioscrobblerEndpoint::embedded("librefm"),
            validation_url: API_BASE.to_string(),
        }
    }
}

impl ScrobblerEndpoints {
    pub(super) fn audioscrobbler(&self, scrobbler: Scrobbler) -> Option<&AudioscrobblerEndpoint> {
        match scrobbler {
            Scrobbler::Lastfm => self.lastfm.as_ref(),
            Scrobbler::Librefm => self.librefm.as_ref(),
            Scrobbler::ListenBrainz => None,
        }
    }
}

#[derive(Default)]
pub(super) struct ScrobblerState {
    pub(super) connections: [Connection; 3],
    pub(super) attempts: [u64; 3],
    pub(super) endpoints: ScrobblerEndpoints,
    pub(super) overview: ScrobblerOverview,
}
