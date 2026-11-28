use gpui_kit::SharedString;

use crate::artwork::to_tidal_image_url;
use crate::media_session::build_metadata;
use crate::playback::Player;
use crate::reports::format_stream_quality;

const FALLBACK_STATUS: &str = "TIDAL via SONE";
const FALLBACK_QUALITY: &str = "24-BIT 192KHZ FLAC";
const COVER_SIZE: u32 = 320;

pub(super) struct Sample {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub quality: String,
    pub cover_url: Option<SharedString>,
}

impl Sample {
    pub fn from_player(player: &Player) -> Self {
        let Some(track) = player.current_track() else {
            return Self {
                title: "High Hopes".into(),
                artist: "Pink Floyd".into(),
                album: "The Division Bell".into(),
                quality: FALLBACK_QUALITY.into(),
                cover_url: None,
            };
        };
        let metadata = build_metadata(track, false);
        let quality = player
            .stream_info()
            .map(format_stream_quality)
            .filter(|quality| !quality.is_empty())
            .unwrap_or_else(|| FALLBACK_QUALITY.into());
        Self {
            title: metadata.title,
            artist: metadata.artist,
            album: metadata.album,
            quality,
            cover_url: track
                .album
                .as_ref()
                .and_then(|album| album.cover.as_deref())
                .and_then(|cover| to_tidal_image_url(cover, COVER_SIZE)),
        }
    }

    pub fn fill(&self, template: &str) -> String {
        let mut text = String::new();
        let mut rest = template;
        while let Some(start) = rest.find('{') {
            text.push_str(&rest[..start]);
            rest = &rest[start..];
            let (value, length) = match rest {
                _ if rest.starts_with("{track}") => (&self.title, "{track}".len()),
                _ if rest.starts_with("{artist}") => (&self.artist, "{artist}".len()),
                _ if rest.starts_with("{album}") => (&self.album, "{album}".len()),
                _ => {
                    text.push('{');
                    rest = &rest[1..];
                    continue;
                }
            };
            text.push_str(value);
            rest = &rest[length..];
        }
        text.push_str(rest);
        match text.trim() {
            "" => FALLBACK_STATUS.into(),
            text => text.into(),
        }
    }
}
