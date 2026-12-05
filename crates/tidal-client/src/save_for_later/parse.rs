use serde_json::{json, Value};

use super::artwork::{build_mix_images, find_artwork_id, list_related, Index};
use super::duration::iso_duration_seconds;
use super::{
    SaveForLaterDocument, SaveForLaterRef, SaveForLaterType, SavedItem, SavedItemsPage, SavedKind,
};

fn read_artists(index: &Index, resource: &Value) -> Vec<Value> {
    list_related(index, resource, "artists")
        .into_iter()
        .map(|artist| {
            json!({
                "id": read_numeric_id(artist).unwrap_or(0),
                "name": read_text(artist, "name"),
            })
        })
        .collect()
}

fn read_numeric_id(resource: &Value) -> Option<u64> {
    resource.get("id")?.as_str()?.parse().ok()
}

fn read_text<'a>(resource: &'a Value, attribute: &str) -> &'a str {
    resource
        .pointer(&format!("/attributes/{attribute}"))
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn read_flag(resource: &Value, attribute: &str) -> bool {
    resource
        .pointer(&format!("/attributes/{attribute}"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn read_duration(resource: &Value) -> u64 {
    iso_duration_seconds(read_text(resource, "duration"))
}

fn set_present(item: &mut Value, key: &str, value: Option<Value>) {
    if let (Some(value), Some(fields)) = (value, item.as_object_mut()) {
        fields.insert(key.into(), value);
    }
}

fn to_saved(index: &Index, kind: SaveForLaterType, resource: &Value) -> Option<(SavedKind, Value)> {
    if kind != SaveForLaterType::Playlist {
        read_numeric_id(resource)?;
    }
    let id = read_numeric_id(resource);
    let artists = read_artists(index, resource);
    Some(match kind {
        SaveForLaterType::Album => {
            let mut raw = json!({
                "_itemType": "ALBUM",
                "id": id,
                "title": read_text(resource, "title"),
                "artists": artists,
                "artist": artists.first(),
                "explicit": read_flag(resource, "explicit"),
            });
            set_present(
                &mut raw,
                "cover",
                find_artwork_id(index, resource, "coverArt").map(Value::from),
            );
            (SavedKind::Album, raw)
        }
        SaveForLaterType::Track => {
            let mut raw = json!({
                "_itemType": "TRACK",
                "id": id,
                "title": read_text(resource, "title"),
                "duration": read_duration(resource),
                "artists": artists,
                "artist": artists.first(),
                "explicit": read_flag(resource, "explicit"),
            });
            let album = list_related(index, resource, "albums").into_iter().next();
            set_present(
                &mut raw,
                "album",
                album.map(|album| {
                    let mut value = json!({
                        "id": read_numeric_id(album).unwrap_or(0),
                        "title": read_text(album, "title"),
                    });
                    set_present(
                        &mut value,
                        "cover",
                        find_artwork_id(index, album, "coverArt").map(Value::from),
                    );
                    value
                }),
            );
            (SavedKind::Track, raw)
        }
        SaveForLaterType::Artist => {
            let mut raw = json!({
                "_itemType": "ARTIST",
                "id": id,
                "name": read_text(resource, "name"),
            });
            set_present(
                &mut raw,
                "picture",
                find_artwork_id(index, resource, "profileArt").map(Value::from),
            );
            (SavedKind::Artist, raw)
        }
        SaveForLaterType::Playlist => {
            let uuid = resource.get("id")?.as_str()?;
            if read_text(resource, "playlistType") == "MIX" {
                let mut raw = json!({
                    "_itemType": "MIX",
                    "mixId": uuid,
                    "id": uuid,
                    "title": read_text(resource, "name"),
                    "subTitle": read_text(resource, "description"),
                });
                set_present(&mut raw, "images", build_mix_images(index, resource));
                return Some((SavedKind::Mix, raw));
            }
            let mut raw = json!({
                "_itemType": "PLAYLIST",
                "uuid": uuid,
                "title": read_text(resource, "name"),
            });
            let attribute = |name: &str| resource.pointer(&format!("/attributes/{name}")).cloned();
            set_present(
                &mut raw,
                "description",
                attribute("description").filter(|v| !v.is_null()),
            );
            set_present(
                &mut raw,
                "squareImage",
                find_artwork_id(index, resource, "coverArt").map(Value::from),
            );
            set_present(&mut raw, "numberOfTracks", attribute("numberOfTrackItems"));
            set_present(&mut raw, "numberOfVideos", attribute("numberOfVideoItems"));
            if read_text(resource, "playlistType") == "EDITORIAL" {
                set_present(
                    &mut raw,
                    "creator",
                    Some(json!({ "id": 0, "name": "TIDAL" })),
                );
            }
            (SavedKind::Playlist, raw)
        }
        SaveForLaterType::Video => {
            let mut raw = json!({
                "_itemType": "VIDEO",
                "itemType": "video",
                "id": id,
                "title": read_text(resource, "title"),
                "artists": artists,
                "artist": artists.first(),
                "duration": read_duration(resource),
                "explicit": read_flag(resource, "explicit"),
            });
            set_present(
                &mut raw,
                "imageId",
                find_artwork_id(index, resource, "thumbnailArt").map(Value::from),
            );
            (SavedKind::Video, raw)
        }
    })
}

pub(crate) fn parse_page(page: SaveForLaterDocument) -> SavedItemsPage {
    let index: Index = page
        .included
        .iter()
        .filter_map(|resource| {
            let key = (
                resource.get("type")?.as_str()?,
                resource.get("id")?.as_str()?,
            );
            Some((key, resource))
        })
        .collect();
    let items = page
        .data
        .iter()
        .filter_map(|entry| {
            let resource_type = entry.get("type")?.as_str()?;
            let id = entry.get("id")?.as_str()?;
            let kind = SaveForLaterType::from_resource_type(resource_type)?;
            let resource = index.get(&(resource_type, id))?;
            let (saved_kind, raw) = to_saved(&index, kind, resource)?;
            Some(SavedItem {
                reference: SaveForLaterRef::new(kind, id),
                kind: saved_kind,
                added_at: entry
                    .pointer("/meta/addedAt")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                raw,
            })
        })
        .collect();
    SavedItemsPage {
        items,
        next_cursor: page.next_cursor,
    }
}
