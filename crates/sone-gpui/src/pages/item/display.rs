use gpui_kit::SharedString;
use serde_json::Value;

use super::{is_deep_link, is_magazine, magazine_data, rewind_cover_url};
use crate::artwork::{to_tidal_artist_image_url, to_tidal_image_url};
use crate::navigation::format_playlist_count;
use crate::pages::json::{filter_non_empty, JsonExt};

pub fn resolve_artist_image(item: &Value, size: u32) -> Option<SharedString> {
    let artist_uuid =
        filter_non_empty(item.text("picture")).or_else(|| filter_non_empty(item.text("artworkId")));
    if let Some(uuid) = artist_uuid {
        return to_tidal_artist_image_url(uuid, size);
    }
    let fallback = filter_non_empty(item.text("selectedAlbumCoverFallback"))
        .or_else(|| filter_non_empty(item.text("albumCoverFallback")))?;
    to_tidal_image_url(fallback, size)
}

pub fn image(item: &Value, size: u32) -> Option<SharedString> {
    if is_magazine(item) {
        return filter_non_empty(magazine_data(item).text("imageURL"))
            .map(|url| url.to_string().into());
    }
    if is_deep_link(item) {
        return rewind_cover_url(item, size).map(Into::into);
    }
    if let Some(images) = item.object("images") {
        let url = |key: &str| images.get(key).and_then(|v| v.text("url"));
        let image_url = if size <= 320 { url("SMALL") } else { None }
            .or_else(|| if size <= 640 { url("MEDIUM") } else { None })
            .or_else(|| url("LARGE"))
            .or_else(|| url("SMALL"));
        if let Some(image_url) = filter_non_empty(image_url) {
            return Some(image_url.to_string().into());
        }
    }
    let first_url = |key: &str| {
        item.list(key)
            .first()
            .and_then(|entry| entry.text("url"))
            .map(str::to_string)
    };
    if item.get("mixImages").is_some_and(Value::is_array) {
        return Some(first_url("mixImages").unwrap_or_default().into())
            .filter(|u: &SharedString| !u.is_empty());
    }
    if let Some(details) = item.object("detailImages") {
        let url = |key: &str| details.get(key).and_then(|v| v.text("url"));
        if let Some(image_url) =
            filter_non_empty(url("MEDIUM")).or_else(|| filter_non_empty(url("SMALL")))
        {
            return Some(image_url.to_string().into());
        }
    }
    if item.get("detailMixImages").is_some_and(Value::is_array) {
        return Some(first_url("detailMixImages").unwrap_or_default().into())
            .filter(|u: &SharedString| !u.is_empty());
    }
    for key in ["cover", "squareImage", "image"] {
        if let Some(id) = filter_non_empty(item.text(key)) {
            return to_tidal_image_url(id, size);
        }
    }
    if let Some(artist) = resolve_artist_image(item, size.min(320)) {
        return Some(artist);
    }
    if let Some(cover) = item
        .object("album")
        .and_then(|album| filter_non_empty(album.text("cover")))
    {
        return to_tidal_image_url(cover, size);
    }
    if let Some(url) = filter_non_empty(item.text("imageUrl")) {
        return Some(url.to_string().into());
    }
    if let Some(id) = filter_non_empty(item.text("imageId")) {
        return to_tidal_image_url(id, size);
    }
    let path = filter_non_empty(item.text("imagePath"))?;
    Some(
        format!(
            "https://resources.tidal.com/images/{}/{size}x{size}.jpg",
            path.replace('-', "/")
        )
        .into(),
    )
}

fn read_text_info<'a>(item: &'a Value, key: &str) -> Option<&'a str> {
    filter_non_empty(item.object(key).and_then(|info| info.text("text")))
}

pub fn title(item: &Value) -> String {
    if is_magazine(item) {
        return magazine_data(item)
            .text("shortHeader")
            .unwrap_or_default()
            .to_string();
    }
    if is_deep_link(item) {
        let from_data = item.get("data").and_then(|data| data.text("title"));
        return from_data
            .or_else(|| item.text("title"))
            .unwrap_or_default()
            .to_string();
    }
    filter_non_empty(item.text("title"))
        .or_else(|| filter_non_empty(item.text("name")))
        .or_else(|| read_text_info(item, "titleTextInfo"))
        .unwrap_or_default()
        .to_string()
}

fn join_artist_names(artists: &[Value]) -> String {
    artists
        .iter()
        .map(|artist| artist.text("name").unwrap_or_default())
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn subtitle(item: &Value, user_id: Option<u64>) -> String {
    if item.text("_itemType") == Some("FOLDER") {
        let count = item.count("totalNumberOfItems").unwrap_or(0);
        return format!("{count} playlist{}", if count == 1 { "" } else { "s" });
    }
    if is_magazine(item) {
        return magazine_data(item)
            .text("shortSubHeader")
            .unwrap_or_default()
            .to_string();
    }
    let direct = filter_non_empty(item.text("subTitle"))
        .or_else(|| filter_non_empty(item.text("shortSubtitle")))
        .or_else(|| read_text_info(item, "subtitleTextInfo"))
        .or_else(|| read_text_info(item, "subTitleTextInfo"))
        .or_else(|| read_text_info(item, "shortSubtitleTextInfo"));
    if let Some(direct) = direct {
        return direct.to_string();
    }
    let artists = item.list("artists");
    if !artists.is_empty() {
        return join_artist_names(artists);
    }
    if let Some(name) = item
        .object("artist")
        .and_then(|artist| filter_non_empty(artist.text("name")))
    {
        return name.to_string();
    }
    if let Some(creator) = item.object("creator") {
        let creator_id = creator.count("id");
        let label = if user_id.is_some() && creator_id == user_id {
            Some("By You".to_string())
        } else if let Some(name) = filter_non_empty(creator.text("name")) {
            Some(format!("By {name}"))
        } else if creator_id == Some(0) {
            Some("By TIDAL".to_string())
        } else {
            None
        };
        let tracks = item.count("numberOfTracks");
        let videos = item.count("numberOfVideos");
        let count = (tracks.is_some() || videos.is_some()).then(|| {
            format_playlist_count(
                tracks.and_then(|count| u32::try_from(count).ok()),
                videos.and_then(|count| u32::try_from(count).ok()),
            )
        });
        let parts: Vec<String> = [label, count].into_iter().flatten().collect();
        if !parts.is_empty() {
            return parts.join(" \u{b7} ");
        }
    }
    filter_non_empty(item.text("description"))
        .unwrap_or_default()
        .to_string()
}
