use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlaylistSummary {
    pub uuid: String,
    pub title: String,
    pub description: Option<String>,
    pub image: Option<String>,
    pub duration: Option<u32>,
    pub is_public: bool,
    pub number_of_tracks: Option<u32>,
    pub number_of_videos: Option<u32>,
    pub creator_id: Option<u64>,
    pub creator_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistFolder {
    pub id: String,
    pub name: String,
    pub total_number_of_items: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LibraryItem {
    Folder(PlaylistFolder),
    Playlist(PlaylistSummary),
}

pub fn parse_folder_page(body: &Value) -> (Vec<LibraryItem>, Option<String>) {
    let items = body
        .get("items")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_folder_item).collect())
        .unwrap_or_default();
    let cursor = body
        .get("cursor")
        .and_then(Value::as_str)
        .filter(|cursor| !cursor.is_empty())
        .map(str::to_string);
    (items, cursor)
}

fn parse_folder_item(item: &Value) -> Option<LibraryItem> {
    let data = item.get("data")?;
    let read_text =
        |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
    let read_count = |key: &str| data.get(key).and_then(Value::as_u64).map(|n| n as u32);
    if item.get("itemType").and_then(Value::as_str) == Some("FOLDER") {
        let trn = read_text(item, "trn").unwrap_or_default();
        return Some(LibraryItem::Folder(PlaylistFolder {
            id: trn.trim_start_matches("trn:folder:").to_string(),
            name: read_text(item, "name").unwrap_or_default(),
            total_number_of_items: read_count("totalNumberOfItems"),
        }));
    }
    let creator = data.get("creator");
    Some(LibraryItem::Playlist(PlaylistSummary {
        uuid: read_text(data, "uuid")?,
        title: read_text(data, "title").unwrap_or_default(),
        description: read_text(data, "description").filter(|text| !text.is_empty()),
        image: read_text(data, "squareImage")
            .filter(|id| !id.is_empty())
            .or_else(|| read_text(data, "image")),
        duration: read_count("duration"),
        is_public: data
            .get("publicPlaylist")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| read_text(data, "sharingLevel").as_deref() == Some("PUBLIC")),
        number_of_tracks: read_count("numberOfTracks"),
        number_of_videos: read_count("numberOfVideos"),
        creator_id: creator.and_then(|c| c.get("id")).and_then(Value::as_u64),
        creator_name: creator.and_then(|c| read_text(c, "name")),
    }))
}

pub fn format_playlist_count(
    number_of_tracks: Option<u32>,
    number_of_videos: Option<u32>,
) -> String {
    let tracks = number_of_tracks.unwrap_or(0);
    let videos = number_of_videos.unwrap_or(0);
    let mut parts = Vec::new();
    if videos > 0 {
        parts.push(format!(
            "{videos} Video{}",
            if videos == 1 { "" } else { "s" }
        ));
    }
    if tracks > 0 {
        parts.push(format!(
            "{tracks} Track{}",
            if tracks == 1 { "" } else { "s" }
        ));
    }
    if parts.is_empty() {
        parts.push("0 Tracks".to_string());
    }
    parts.join(" · ")
}

pub fn format_folder_subtitle(count: Option<u32>) -> String {
    match count {
        None => "Folder".to_string(),
        Some(1) => "1 playlist".to_string(),
        Some(n) => format!("{n} playlists"),
    }
}

pub fn is_own_playlist(playlist: &PlaylistSummary, user_id: Option<u64>) -> bool {
    match user_id {
        None => true,
        Some(user_id) => playlist.creator_id == Some(user_id),
    }
}

pub fn resolve_creator_name(playlist: &PlaylistSummary) -> Option<String> {
    match (&playlist.creator_name, playlist.creator_id) {
        (Some(name), _) if !name.is_empty() => Some(name.clone()),
        (_, Some(0)) => Some("TIDAL".to_string()),
        _ => None,
    }
}

pub fn format_playlist_subtitle(playlist: &PlaylistSummary, user_id: Option<u64>) -> String {
    let creator = if is_own_playlist(playlist, user_id) {
        Some("You".to_string())
    } else {
        resolve_creator_name(playlist)
    };
    let count = playlist
        .number_of_tracks
        .map(|_| format_playlist_count(playlist.number_of_tracks, playlist.number_of_videos));
    let subtitle = [creator, count]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if subtitle.is_empty() {
        "Playlist".to_string()
    } else {
        subtitle
    }
}

#[cfg(test)]
mod tests {
    use super::{
        format_folder_subtitle, format_playlist_count, format_playlist_subtitle, parse_folder_page,
        LibraryItem, PlaylistFolder, PlaylistSummary,
    };
    use serde_json::json;

    fn make_summary(creator_id: Option<u64>, creator_name: Option<&str>) -> PlaylistSummary {
        PlaylistSummary {
            uuid: "uuid".into(),
            title: "Mix".into(),
            number_of_tracks: Some(3),
            creator_id,
            creator_name: creator_name.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn a_folder_page_yields_folders_playlists_and_the_next_cursor() {
        let body = json!({
            "items": [
                {
                    "itemType": "FOLDER",
                    "trn": "trn:folder:abc",
                    "name": "Road",
                    "data": { "totalNumberOfItems": 4 }
                },
                {
                    "itemType": "PLAYLIST",
                    "data": {
                        "uuid": "p1",
                        "title": "Morning",
                        "squareImage": "sq-id",
                        "image": "wide-id",
                        "numberOfTracks": 12,
                        "description": "Fresh picks",
                        "duration": 3000,
                        "sharingLevel": "PUBLIC",
                        "creator": { "id": 7, "name": null }
                    }
                }
            ],
            "cursor": "next"
        });

        let (items, cursor) = parse_folder_page(&body);

        assert_eq!(cursor.as_deref(), Some("next"));
        assert_eq!(
            items,
            vec![
                LibraryItem::Folder(PlaylistFolder {
                    id: "abc".into(),
                    name: "Road".into(),
                    total_number_of_items: Some(4),
                }),
                LibraryItem::Playlist(PlaylistSummary {
                    uuid: "p1".into(),
                    title: "Morning".into(),
                    description: Some("Fresh picks".into()),
                    image: Some("sq-id".into()),
                    duration: Some(3000),
                    is_public: true,
                    number_of_tracks: Some(12),
                    number_of_videos: None,
                    creator_id: Some(7),
                    creator_name: None,
                }),
            ]
        );
    }

    #[test]
    fn an_empty_cursor_ends_the_pages() {
        let (items, cursor) = parse_folder_page(&json!({ "items": [], "cursor": "" }));
        assert!(items.is_empty());
        assert!(cursor.is_none());
    }

    #[test]
    fn count_labels_match_the_web_wording() {
        assert_eq!(format_playlist_count(Some(1), None), "1 Track");
        assert_eq!(
            format_playlist_count(Some(12), Some(2)),
            "2 Videos · 12 Tracks"
        );
        assert_eq!(format_playlist_count(None, None), "0 Tracks");
        assert_eq!(format_folder_subtitle(None), "Folder");
        assert_eq!(format_folder_subtitle(Some(1)), "1 playlist");
        assert_eq!(format_folder_subtitle(Some(0)), "0 playlists");
    }

    #[test]
    fn subtitles_name_the_creator_unless_the_playlist_is_yours() {
        assert_eq!(
            format_playlist_subtitle(&make_summary(Some(7), None), Some(7)),
            "You · 3 Tracks"
        );
        assert_eq!(
            format_playlist_subtitle(&make_summary(Some(0), None), Some(7)),
            "TIDAL · 3 Tracks"
        );
        assert_eq!(
            format_playlist_subtitle(&make_summary(Some(9), Some("Ana")), Some(7)),
            "Ana · 3 Tracks"
        );
        let mut unknown_count = make_summary(Some(9), None);
        unknown_count.number_of_tracks = None;
        assert_eq!(
            format_playlist_subtitle(&unknown_count, Some(7)),
            "Playlist"
        );
    }
}
