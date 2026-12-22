use serde_json::{json, Value};
use sone_core::SoneError;
use tidal_client::save_for_later::{SaveForLaterRef, SaveForLaterType};
use tidal_client::tidal_api::{find_next_offset, FavoriteKind, TidalClient, TidalTrack};

use crate::collection::HeartTarget;
use crate::library::format_display_title;
use crate::navigation::{MixInfo, PlaylistFolder, PlaylistSummary};
use crate::playback::is_video;
use crate::share::ShareTarget;

const MAX_LABEL_LENGTH: usize = 30;
const MAX_PLAYLIST_LABEL_LENGTH: usize = 25;
const TRACK_LIMIT: u32 = 100;
const MAX_ALBUM_PAGES: u32 = 200;

#[derive(Clone)]
pub struct PlaylistContext {
    pub uuid: String,
}

#[derive(Clone)]
pub struct TrackTarget {
    pub track: TidalTrack,
    pub playlist: Option<PlaylistContext>,
}

#[derive(Clone)]
pub enum MediaTarget {
    Album {
        album_id: u64,
        title: String,
    },
    Playlist {
        playlist: PlaylistSummary,
        is_user_playlist: bool,
    },
    Artist {
        artist_id: u64,
        name: String,
    },
    Mix {
        mix_id: String,
        info: MixInfo,
    },
    Video(Box<TidalTrack>),
}

#[derive(Clone)]
pub enum MenuTarget {
    Track(Box<TrackTarget>),
    Media(MediaTarget),
    Folder(PlaylistFolder),
}

fn truncate(text: &str, max_length: usize) -> String {
    if text.chars().count() <= max_length {
        return text.to_string();
    }
    let head: String = text.chars().take(max_length - 2).collect();
    format!("{head}…")
}

pub fn truncate_label(text: &str) -> String {
    truncate(text, MAX_LABEL_LENGTH)
}

pub fn truncate_playlist_label(text: &str) -> String {
    truncate(text, MAX_PLAYLIST_LABEL_LENGTH)
}

pub fn is_unavailable(track: &TidalTrack) -> bool {
    !is_video(track) && (track.stream_ready == Some(false) || track.allow_streaming == Some(false))
}

pub fn read_radio_id(mixes: Option<&Value>) -> Option<String> {
    mixes?
        .get("TRACK_MIX")?
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

impl TrackTarget {
    pub fn label(&self) -> String {
        truncate_label(&format_display_title(&self.track))
    }

    pub fn favorite_kind(&self) -> FavoriteKind {
        if is_video(&self.track) {
            FavoriteKind::Video
        } else {
            FavoriteKind::Track
        }
    }

    pub fn save_reference(&self) -> SaveForLaterRef {
        let kind = if is_video(&self.track) {
            SaveForLaterType::Video
        } else {
            SaveForLaterType::Track
        };
        SaveForLaterRef::new(kind, self.track.id)
    }

    pub fn has_radio(&self) -> bool {
        let is_known_without_radio =
            self.track.mixes.is_some() && read_radio_id(self.track.mixes.as_ref()).is_none();
        !is_video(&self.track) && !is_known_without_radio
    }

    pub fn share_target(&self) -> ShareTarget<'_> {
        if is_video(&self.track) {
            ShareTarget::Video(self.track.id)
        } else {
            ShareTarget::Track(self.track.id)
        }
    }
}

impl MediaTarget {
    pub fn title(&self) -> &str {
        match self {
            Self::Album { title, .. } => title,
            Self::Playlist { playlist, .. } => &playlist.title,
            Self::Artist { name, .. } => name,
            Self::Mix { info, .. } => &info.title,
            Self::Video(track) => &track.title,
        }
    }

    pub fn pin_key(&self) -> Option<String> {
        match self {
            Self::Album { album_id, .. } => Some(format!("album-{album_id}")),
            Self::Playlist { playlist, .. } => Some(format!("playlist-{}", playlist.uuid)),
            Self::Artist { artist_id, .. } => Some(format!("artist-{artist_id}")),
            Self::Mix { mix_id, .. } => Some(format!("mix-{mix_id}")),
            Self::Video(_) => None,
        }
    }

    pub fn favorite(&self) -> Option<(FavoriteKind, String)> {
        match self {
            Self::Album { album_id, .. } => Some((FavoriteKind::Album, album_id.to_string())),
            Self::Playlist { playlist, .. } => {
                Some((FavoriteKind::Playlist, playlist.uuid.clone()))
            }
            Self::Artist { artist_id, .. } => Some((FavoriteKind::Artist, artist_id.to_string())),
            Self::Mix { mix_id, .. } => Some((FavoriteKind::Mix, mix_id.clone())),
            Self::Video(_) => None,
        }
    }

    pub fn save_reference(&self) -> SaveForLaterRef {
        match self {
            Self::Album { album_id, .. } => SaveForLaterRef::new(SaveForLaterType::Album, album_id),
            Self::Playlist { playlist, .. } => {
                SaveForLaterRef::new(SaveForLaterType::Playlist, &playlist.uuid)
            }
            Self::Artist { artist_id, .. } => {
                SaveForLaterRef::new(SaveForLaterType::Artist, artist_id)
            }
            Self::Mix { mix_id, .. } => SaveForLaterRef::new(SaveForLaterType::Playlist, mix_id),
            Self::Video(track) => SaveForLaterRef::new(SaveForLaterType::Video, track.id),
        }
    }

    pub fn heart_target(&self) -> Option<HeartTarget> {
        if let Self::Video(track) = self {
            return Some(HeartTarget::for_track(track));
        }
        let (kind, id) = self.favorite()?;
        Some(HeartTarget {
            kind,
            id,
            item: self.favorite_item(),
        })
    }

    pub fn favorite_item(&self) -> Option<Value> {
        match self {
            Self::Mix { mix_id, info } => Some(json!({
                "id": mix_id,
                "title": info.title,
                "subTitle": info.subtitle,
                "images": info.image.as_ref().map(|url| json!({
                    "SMALL": { "url": url },
                    "MEDIUM": { "url": url },
                })),
            })),
            _ => None,
        }
    }

    pub fn source_kind(&self) -> &'static str {
        match self {
            Self::Album { .. } => "album",
            Self::Playlist { .. } => "playlist",
            Self::Artist { .. } => "artist",
            Self::Mix { .. } => "mix",
            Self::Video(_) => "item",
        }
    }

    pub fn source_id(&self) -> String {
        match self {
            Self::Album { album_id, .. } => album_id.to_string(),
            Self::Playlist { playlist, .. } => playlist.uuid.clone(),
            Self::Artist { artist_id, .. } => artist_id.to_string(),
            Self::Mix { mix_id, .. } => mix_id.clone(),
            Self::Video(track) => track.id.to_string(),
        }
    }

    pub fn share_target(&self) -> ShareTarget<'_> {
        match self {
            Self::Album { album_id, .. } => ShareTarget::Album(*album_id),
            Self::Playlist { playlist, .. } => ShareTarget::Playlist(&playlist.uuid),
            Self::Artist { artist_id, .. } => ShareTarget::Artist(*artist_id),
            Self::Mix { mix_id, .. } => ShareTarget::Mix(mix_id),
            Self::Video(track) => ShareTarget::Video(track.id),
        }
    }

    pub async fn load_tracks(self, client: TidalClient) -> Result<Vec<TidalTrack>, String> {
        let result = match self {
            Self::Album { album_id, .. } => load_album_tracks(&client, album_id).await,
            Self::Playlist { playlist, .. } => client.get_playlist_tracks(&playlist.uuid).await,
            Self::Artist { artist_id, .. } => {
                client.get_artist_top_tracks(artist_id, TRACK_LIMIT).await
            }
            Self::Mix { mix_id, .. } => client.get_mix_items(&mix_id).await.map(|mix| mix.tracks),
            Self::Video(track) => Ok(vec![*track]),
        };
        result.map_err(|e| e.log_safe())
    }
}

async fn load_album_tracks(
    client: &TidalClient,
    album_id: u64,
) -> Result<Vec<TidalTrack>, SoneError> {
    let mut tracks = Vec::new();
    let mut offset = 0;
    for _ in 0..MAX_ALBUM_PAGES {
        let page = client
            .get_album_tracks(album_id, offset, TRACK_LIMIT)
            .await?;
        tracks.extend(page.items);
        match find_next_offset(offset, TRACK_LIMIT, page.total_number_of_items) {
            Some(next_offset) => offset = next_offset,
            None => break,
        }
    }
    Ok(tracks)
}

#[cfg(test)]
mod tests {
    use super::{is_unavailable, truncate_label, TrackTarget};
    use tidal_client::tidal_api::TidalTrack;

    fn make_track(fields: serde_json::Value) -> TidalTrack {
        let mut value = serde_json::json!({ "id": 1, "title": "Song", "duration": 1 });
        for (key, field) in fields.as_object().unwrap() {
            value[key] = field.clone();
        }
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn long_labels_are_cut_at_thirty_characters() {
        assert_eq!(truncate_label("Короткое имя"), "Короткое имя");
        let long_label = truncate_label(&"я".repeat(31));
        assert_eq!(long_label, format!("{}…", "я".repeat(28)));
    }

    #[test]
    fn a_radio_is_offered_unless_the_track_is_known_to_have_none() {
        let has_radio = |fields| {
            let target = TrackTarget {
                track: make_track(fields),
                playlist: None,
            };
            target.has_radio()
        };
        assert!(has_radio(serde_json::json!({})));
        assert!(has_radio(
            serde_json::json!({ "mixes": { "TRACK_MIX": "m" } })
        ));
        assert!(!has_radio(serde_json::json!({ "mixes": {} })));
        assert!(!has_radio(serde_json::json!({ "itemType": "video" })));
    }

    #[test]
    fn only_tracks_that_cannot_stream_are_unavailable() {
        assert!(is_unavailable(&make_track(
            serde_json::json!({ "streamReady": false })
        )));
        assert!(!is_unavailable(&make_track(serde_json::json!({}))));
        assert!(!is_unavailable(&make_track(
            serde_json::json!({ "streamReady": false, "itemType": "video" })
        )));
    }
}
