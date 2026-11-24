use serde_json::Value;
use sone_store::{Favorite, Folder, FolderEntry, FolderItem, Playlist};
use tidal_client::tidal_api::FavoriteEntry;

pub(crate) struct FolderPage {
    pub(crate) entries: Vec<FolderEntry>,
    pub(crate) item_count: u32,
    pub(crate) cursor: Option<String>,
    pub(crate) last_modified: Option<String>,
}

fn read_text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn read_count(value: &Value, key: &str) -> Option<u32> {
    value.get(key).and_then(Value::as_u64).map(|n| n as u32)
}

pub(crate) fn parse_folder_page(body: &Value) -> FolderPage {
    let items = body.get("items").and_then(Value::as_array);
    FolderPage {
        entries: items
            .into_iter()
            .flatten()
            .filter_map(parse_entry)
            .collect(),
        item_count: items.map_or(0, Vec::len) as u32,
        cursor: read_text(body, "cursor"),
        last_modified: read_text(body, "lastModifiedAt"),
    }
}

fn parse_entry(entry: &Value) -> Option<FolderEntry> {
    let data = entry.get("data")?;
    let last_modified = read_text(entry, "lastModifiedAt").unwrap_or_default();
    let item = match entry.get("itemType").and_then(Value::as_str) {
        Some("FOLDER") => FolderItem::Folder(Folder {
            id: read_text(entry, "trn")?
                .trim_start_matches("trn:folder:")
                .to_string(),
            name: read_text(entry, "name").unwrap_or_default(),
            number_of_items: read_count(data, "totalNumberOfItems").unwrap_or(0),
            last_modified,
        }),
        _ => FolderItem::Playlist(parse_playlist(data, last_modified)?),
    };
    Some(FolderEntry {
        item,
        added_at: read_text(entry, "addedAt").unwrap_or_default(),
    })
}

pub(crate) fn parse_playlist(data: &Value, last_modified: String) -> Option<Playlist> {
    let creator = data.get("creator");
    let is_public = data
        .get("publicPlaylist")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| read_text(data, "sharingLevel").as_deref() == Some("PUBLIC"));
    Some(Playlist {
        uuid: read_text(data, "uuid")?,
        title: read_text(data, "title").unwrap_or_default(),
        description: read_text(data, "description"),
        image: read_text(data, "squareImage").or_else(|| read_text(data, "image")),
        duration: read_count(data, "duration"),
        number_of_tracks: read_count(data, "numberOfTracks"),
        number_of_videos: read_count(data, "numberOfVideos"),
        creator_id: creator.and_then(|c| c.get("id")).and_then(Value::as_u64),
        creator_name: creator.and_then(|c| read_text(c, "name")),
        is_public,
        last_modified: read_text(data, "lastUpdated").unwrap_or(last_modified),
    })
}

pub(crate) fn to_favorite(entry: FavoriteEntry) -> Favorite {
    Favorite {
        id: entry.id,
        added_at: entry.added_at,
        item: entry.item,
    }
}
