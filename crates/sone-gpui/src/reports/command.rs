use sone_services::scrobble::{ScrobbleProvider, ScrobbleTrack};
use sone_services::tidal_report::StreamMeta;
use tidal_client::tidal_api::{StreamInfo, TidalTrack};
use tokio::sync::oneshot;

use crate::media_session::build_metadata;
use crate::playback::PlayStart;

const UNKNOWN_ARTIST: &str = "Unknown Artist";

#[derive(Debug, Clone, PartialEq)]
pub struct DiscordTrack {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: String,
    pub duration_secs: f64,
    pub url: String,
    pub quality_text: String,
}

#[derive(Debug)]
pub struct TidalPlay {
    pub track_id: u64,
    pub duration_secs: u32,
    pub source: Option<(String, String)>,
    pub meta: StreamMeta,
    pub is_offline: bool,
}

#[derive(Debug)]
pub struct StartReport {
    pub scrobble: ScrobbleTrack,
    pub discord: DiscordTrack,
    pub tidal: TidalPlay,
}

pub struct NewScrobbler(pub Box<dyn ScrobbleProvider>);

impl std::fmt::Debug for NewScrobbler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("NewScrobbler").field(&self.0.name()).finish()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScrobblerStatus {
    pub name: String,
    pub is_connected: bool,
    pub username: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScrobblerOverview {
    pub statuses: Vec<ScrobblerStatus>,
    pub queue_size: usize,
}

impl ScrobblerOverview {
    pub fn find_status(&self, name: &str) -> Option<&ScrobblerStatus> {
        self.statuses.iter().find(|status| status.name == name)
    }
}

#[derive(Debug)]
pub enum ReportCommand {
    Started(Box<StartReport>),
    Paused {
        position_secs: f64,
    },
    Resumed {
        position_secs: f64,
    },
    Seeked {
        position_secs: f64,
    },
    Finished,
    Stopped,
    Checkpoint,
    Drain,
    SetPlayReporting(bool),
    SetDiscordEnabled(bool),
    SetDiscordStatusText(String),
    AddScrobbler(NewScrobbler),
    RemoveScrobbler(String),
    ListScrobblers(oneshot::Sender<ScrobblerOverview>),
    SignedIn,
    SignedOut,
    SessionEnded,
    Quit(oneshot::Sender<()>),
    #[cfg(test)]
    Barrier(oneshot::Sender<()>),
}

impl StartReport {
    pub fn new(start: &PlayStart, timestamp: i64, is_offline: bool) -> Self {
        let track = &start.track;
        let metadata = build_metadata(track, false);
        let discord = DiscordTrack {
            title: metadata.title,
            artist: metadata.artist,
            album: metadata.album,
            art_url: metadata.art_url,
            duration_secs: metadata.duration_secs,
            url: metadata.url.unwrap_or_default(),
            quality_text: start
                .stream_info
                .as_ref()
                .map(format_stream_quality)
                .unwrap_or_default(),
        };
        let scrobble = ScrobbleTrack {
            artist: list_artists(track),
            track: track.title.clone(),
            album: track
                .album
                .as_ref()
                .map(|album| album.title.clone())
                .filter(|title| !title.is_empty()),
            album_artist: None,
            duration_secs: track.duration,
            track_number: track.track_number.filter(|number| *number != 0),
            timestamp,
            chosen_by_user: start.is_chosen_by_user,
            isrc: track.isrc.clone().filter(|isrc| !isrc.is_empty()),
            track_id: Some(track.id).filter(|id| *id != 0),
            recording_mbid: None,
            artist_primary: primary_artist(track),
            artist_mbids: Vec::new(),
        };
        let tidal = TidalPlay {
            track_id: track.id,
            duration_secs: track.duration,
            source: start
                .source
                .as_ref()
                .map(|source| (source.kind.clone(), source.id.clone())),
            meta: make_stream_meta(start.stream_info.as_ref(), timestamp),
            is_offline,
        };
        Self {
            scrobble,
            discord,
            tidal,
        }
    }
}

fn make_stream_meta(info: Option<&StreamInfo>, timestamp: i64) -> StreamMeta {
    let or_default = |value: Option<&String>, default: &str| {
        value.cloned().unwrap_or_else(|| default.to_string())
    };
    StreamMeta {
        actual_product_id: info.and_then(|info| info.track_id),
        quality: or_default(
            info.and_then(|info| info.audio_quality.as_ref()),
            "LOSSLESS",
        ),
        audio_mode: or_default(info.and_then(|info| info.audio_mode.as_ref()), "STEREO"),
        presentation: or_default(
            info.and_then(|info| info.asset_presentation.as_ref()),
            "FULL",
        ),
        at_ms: timestamp * 1000,
    }
}

fn list_artists(track: &TidalTrack) -> String {
    match track.artists.as_ref().filter(|artists| !artists.is_empty()) {
        Some(artists) => {
            let names: Vec<&str> = artists.iter().map(|artist| artist.name.as_str()).collect();
            names.join(", ")
        }
        None => lone_artist(track),
    }
}

fn primary_artist(track: &TidalTrack) -> String {
    let Some(artists) = track.artists.as_ref().filter(|artists| !artists.is_empty()) else {
        return lone_artist(track);
    };
    let is_main = |artist: &&tidal_client::tidal_api::TidalArtist| {
        artist.artist_type.as_deref() == Some("MAIN")
    };
    let main = artists.iter().find(is_main).unwrap_or(&artists[0]);
    main.name.clone()
}

fn lone_artist(track: &TidalTrack) -> String {
    track
        .artist
        .as_ref()
        .map(|artist| artist.name.as_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(UNKNOWN_ARTIST)
        .to_string()
}

pub(crate) fn format_stream_quality(info: &StreamInfo) -> String {
    let mut parts = Vec::new();
    if let Some(bit_depth) = info.bit_depth.filter(|depth| *depth != 0) {
        parts.push(format!("{bit_depth}-BIT"));
    }
    if let Some(sample_rate) = info.sample_rate.filter(|rate| *rate != 0) {
        let khz = f64::from(sample_rate) / 1000.;
        let text = match sample_rate % 1000 {
            0 => format!("{khz}"),
            _ => format!("{khz:.1}"),
        };
        parts.push(format!("{text}KHZ"));
    }
    if let Some(codec) = info.codec.as_ref().filter(|codec| !codec.is_empty()) {
        parts.push(codec.to_uppercase());
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{format_stream_quality, make_stream_meta};

    fn make_info(value: serde_json::Value) -> tidal_client::tidal_api::StreamInfo {
        let mut info = json!({ "url": "" });
        info.as_object_mut()
            .unwrap()
            .extend(value.as_object().unwrap().clone());
        serde_json::from_value(info).unwrap()
    }

    #[test]
    fn the_stream_quality_lists_depth_rate_and_codec() {
        let info = make_info(json!({ "bitDepth": 24, "sampleRate": 192000, "codec": "flac" }));
        assert_eq!(format_stream_quality(&info), "24-BIT 192KHZ FLAC");
        let info = make_info(json!({ "bitDepth": 16, "sampleRate": 44100, "codec": "flac" }));
        assert_eq!(format_stream_quality(&info), "16-BIT 44.1KHZ FLAC");
        assert_eq!(format_stream_quality(&make_info(json!({}))), "");
    }

    #[test]
    fn a_stream_meta_carries_the_served_presentation() {
        let preview = make_info(json!({ "assetPresentation": "PREVIEW" }));
        assert_eq!(make_stream_meta(Some(&preview), 0).presentation, "PREVIEW");
        assert_eq!(make_stream_meta(None, 0).presentation, "FULL");
    }
}
