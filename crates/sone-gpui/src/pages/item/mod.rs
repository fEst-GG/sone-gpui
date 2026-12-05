use serde_json::Value;

use super::json::{filter_non_empty, JsonExt};
use crate::navigation::{AppView, MixInfo, PlaylistFolder, PlaylistSummary};

const MY_TRACKS_URI: &str = "tidal://my-collection/tracks";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Folder,
    Magazine,
    DeepLink,
    Video,
    Mix,
    Artist,
    Track,
    Playlist,
    Album,
    Unknown,
}

pub fn item_type(item: &Value) -> &str {
    item.text("_itemType")
        .or_else(|| item.text("type"))
        .unwrap_or("")
}

pub fn is_magazine(item: &Value) -> bool {
    item.text("type") == Some("MAGAZINE") || item.text("_itemType") == Some("MAGAZINE")
}

pub fn is_deep_link(item: &Value) -> bool {
    item.text("type") == Some("DEEP_LINK") || item.text("_itemType") == Some("DEEP_LINK")
}

pub fn magazine_data(item: &Value) -> &Value {
    item.get("data").unwrap_or(item)
}

pub fn is_video(item: &Value, section_type: Option<&str>) -> bool {
    let kind = item_type(item);
    section_type == Some("VIDEO_LIST") || kind == "VIDEO" || kind == "Music Video"
}

pub fn is_artist(item: &Value, section_type: Option<&str>) -> bool {
    section_type == Some("ARTIST_LIST")
        || item_type(item) == "ARTIST"
        || (item.get("picture").is_some()
            && !is_truthy(item, "cover")
            && item.get("album").is_none()
            && item.get("images").is_none()
            && item.get("mixType").is_none())
}

pub fn is_track(item: &Value, section_type: Option<&str>) -> bool {
    section_type == Some("TRACK_LIST")
        || item_type(item) == "TRACK"
        || (item.get("duration").is_some()
            && (item.get("artist").is_some() || item.get("artists").is_some())
            && item.get("album").is_some())
}

pub fn is_mix(item: &Value, section_type: Option<&str>) -> bool {
    section_type == Some("MIX_LIST")
        || item_type(item) == "MIX"
        || item.get("mixType").is_some()
        || item.get("mixImages").is_some()
}

fn is_truthy(item: &Value, key: &str) -> bool {
    match item.get(key) {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}

pub fn is_my_tracks(item: &Value) -> bool {
    if item.text("id") == Some(MY_TRACKS_URI) {
        return true;
    }
    if is_deep_link(item) {
        let data = item.get("data");
        let url = data
            .and_then(|data| data.text("url"))
            .or_else(|| data.and_then(|data| data.text("id")));
        return url == Some(MY_TRACKS_URI);
    }
    title(item) == "My Tracks"
        && !is_truthy(item, "uuid")
        && !is_truthy(item, "mixId")
        && !is_truthy(item, "cover")
}

pub fn kind(item: &Value, section_type: Option<&str>) -> ItemKind {
    if item.text("_itemType") == Some("FOLDER") {
        return ItemKind::Folder;
    }
    if is_deep_link(item) {
        return ItemKind::DeepLink;
    }
    if is_magazine(item) {
        return ItemKind::Magazine;
    }
    if is_video(item, section_type) {
        return ItemKind::Video;
    }
    if is_mix(item, section_type) {
        return ItemKind::Mix;
    }
    if is_artist(item, section_type) {
        return ItemKind::Artist;
    }
    if is_track(item, section_type) {
        return ItemKind::Track;
    }
    if is_truthy(item, "uuid") {
        return ItemKind::Playlist;
    }
    if is_truthy(item, "id") {
        return ItemKind::Album;
    }
    ItemKind::Unknown
}

pub fn id_text(item: &Value) -> String {
    if is_magazine(item) {
        let data = magazine_data(item);
        return data
            .text("artifactId")
            .map(str::to_string)
            .or_else(|| data.count("id").map(|id| id.to_string()))
            .unwrap_or_default();
    }
    if let Some(id) = item.count("id") {
        return id.to_string();
    }
    item.text("id")
        .or_else(|| item.text("uuid"))
        .or_else(|| item.text("mixId"))
        .or_else(|| item.text("apiPath"))
        .unwrap_or_default()
        .to_string()
}

pub fn mix_id(item: &Value) -> Option<String> {
    filter_non_empty(item.text("mixId"))
        .map(str::to_string)
        .or_else(|| item.count("id").map(|id| id.to_string()))
        .or_else(|| filter_non_empty(item.text("id")).map(str::to_string))
}

pub fn creator_name(item: &Value) -> Option<String> {
    let creator = item.object("creator")?;
    filter_non_empty(creator.text("name"))
        .map(str::to_string)
        .or_else(|| (creator.count("id") == Some(0)).then(|| "TIDAL".to_string()))
}

pub fn parse_playlist_summary(item: &Value) -> Option<PlaylistSummary> {
    let uuid = filter_non_empty(item.text("uuid"))?.to_string();
    Some(PlaylistSummary {
        uuid,
        title: item.text("title").unwrap_or_default().to_string(),
        description: filter_non_empty(item.text("description")).map(str::to_string),
        image: filter_non_empty(item.text("squareImage"))
            .or_else(|| filter_non_empty(item.text("image")))
            .map(str::to_string),
        duration: item.count("duration").map(|d| d as u32),
        is_public: item.flag("publicPlaylist").unwrap_or(false),
        number_of_tracks: item.count("numberOfTracks").map(|n| n as u32),
        number_of_videos: item.count("numberOfVideos").map(|n| n as u32),
        creator_id: item.object("creator").and_then(|c| c.count("id")),
        creator_name: creator_name(item),
    })
}

pub fn build_mix_view(item: &Value) -> Option<AppView> {
    let mix_id = mix_id(item)?;
    Some(AppView::Mix {
        mix_id,
        info: Some(MixInfo {
            title: title(item),
            image: image(item, 320).map(|url| url.to_string()),
            subtitle: Some(subtitle(item, None)).filter(|text| !text.is_empty()),
            mix_type: item
                .text("type")
                .or_else(|| item.text("mixType"))
                .map(str::to_string),
            ..Default::default()
        }),
    })
}

pub fn build_album_view(album: &Value) -> Option<AppView> {
    Some(AppView::Album {
        album_id: album.count("id")?,
        title: album.text("title").unwrap_or_default().to_string(),
    })
}

pub fn build_artist_view(artist: &Value) -> Option<AppView> {
    Some(AppView::Artist {
        artist_id: artist.count("id").filter(|id| *id != 0)?,
        name: filter_non_empty(artist.text("name"))
            .map(str::to_string)
            .unwrap_or_else(|| title(artist)),
    })
}

pub fn build_folder_view(item: &Value) -> Option<AppView> {
    Some(AppView::PlaylistFolder(PlaylistFolder {
        id: item.text("id")?.to_string(),
        name: item.text("name").unwrap_or_default().to_string(),
        total_number_of_items: item.count("totalNumberOfItems").map(|count| count as u32),
    }))
}

pub fn build_playlist_view(item: &Value) -> Option<AppView> {
    Some(AppView::Playlist {
        playlist: parse_playlist_summary(item)?,
        is_user_playlist: false,
    })
}

pub enum ItemAction {
    Open(AppView),
    OpenUrl(String),
    PlayVideo,
    PlayTrack,
    None,
}

pub fn resolve_action(item: &Value, section_type: Option<&str>) -> ItemAction {
    if is_my_tracks(item) {
        return ItemAction::Open(AppView::Favorites);
    }
    if let Some(url) = task_url(item).or_else(|| external_deep_link_url(item)) {
        return ItemAction::OpenUrl(url.to_string());
    }
    let magazine = is_magazine(item);
    let promo = if magazine { magazine_data(item) } else { item };
    if let (Some(artifact_id), Some(promo_type)) = (
        filter_non_empty(promo.text("artifactId")),
        filter_non_empty(promo.text("type")),
    ) {
        let title = filter_non_empty(promo.text("shortHeader"))
            .or_else(|| filter_non_empty(promo.text("header")))
            .unwrap_or_default()
            .to_string();
        let numeric = artifact_id.parse::<u64>().ok();
        match promo_type {
            "PLAYLIST" => {
                return ItemAction::Open(AppView::Playlist {
                    playlist: PlaylistSummary {
                        uuid: artifact_id.to_string(),
                        title,
                        image: filter_non_empty(promo.text("imageURL"))
                            .or_else(|| filter_non_empty(promo.text("imageId")))
                            .map(str::to_string),
                        ..Default::default()
                    },
                    is_user_playlist: false,
                })
            }
            "EXTURL" => return ItemAction::OpenUrl(artifact_id.to_string()),
            "VIDEO" => return ItemAction::PlayVideo,
            "ALBUM" => {
                if let Some(album_id) = numeric {
                    return ItemAction::Open(AppView::Album { album_id, title });
                }
            }
            "ARTIST" => {
                if let Some(artist_id) = numeric {
                    return ItemAction::Open(AppView::Artist {
                        artist_id,
                        name: title,
                    });
                }
            }
            _ => {}
        }
    }
    if magazine {
        return ItemAction::None;
    }
    match kind(item, section_type) {
        ItemKind::Video => ItemAction::PlayVideo,
        ItemKind::Track => ItemAction::PlayTrack,
        ItemKind::Mix => build_mix_view(item).map_or(ItemAction::None, ItemAction::Open),
        ItemKind::Artist => build_artist_view(item).map_or(ItemAction::None, ItemAction::Open),
        ItemKind::Playlist => build_playlist_view(item).map_or(ItemAction::None, ItemAction::Open),
        ItemKind::Album => build_album_view(item).map_or(ItemAction::None, ItemAction::Open),
        ItemKind::Folder => build_folder_view(item).map_or(ItemAction::None, ItemAction::Open),
        _ => ItemAction::None,
    }
}

pub fn format_artist_album_subtitle(item: &Value, artist_id: u64) -> Option<String> {
    let year = item
        .text("releaseDate")
        .filter(|date| date.len() >= 4 && date.chars().take(4).all(|c| c.is_ascii_digit()))?;
    let year = &year[..4];
    let artists: Vec<&Value> = if item.get("artists").is_some_and(Value::is_array) {
        item.list("artists").iter().collect()
    } else {
        item.object("artist").into_iter().collect()
    };
    if !artists.is_empty() && !artists.iter().any(|a| a.count("id") == Some(artist_id)) {
        let names = artists
            .iter()
            .map(|a| a.text("name").unwrap_or_default())
            .collect::<Vec<_>>()
            .join(", ");
        return Some(format!("{names} \u{b7} {year}"));
    }
    let label = match item.text("type") {
        Some("ALBUM") => Some("Album"),
        Some("EP") => Some("EP"),
        Some("SINGLE") => Some("Single"),
        _ => None,
    };
    Some(match label {
        Some(label) => format!("{year} \u{b7} {label}"),
        None => year.to_string(),
    })
}

mod display;
mod links;

pub use display::{image, resolve_artist_image, subtitle, title};
pub use links::{external_deep_link_url, rewind_cover_url, task_url};

#[cfg(test)]
mod tests;
