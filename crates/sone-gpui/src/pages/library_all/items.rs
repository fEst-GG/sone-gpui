use serde_json::{json, Value};
use sone_store::{FolderEntry, FolderItem};
use sone_sync::parse_folder_page;

use crate::navigation::LibraryFilter;
use crate::pages::json::JsonExt;

pub struct FolderPageItems {
    pub items: Vec<Value>,
    pub cursor: Option<String>,
    pub entry_count: usize,
}

pub fn parse_folder_page_items(body: &Value) -> FolderPageItems {
    let page = parse_folder_page(body);
    FolderPageItems {
        items: page.entries.iter().map(read_entry).collect(),
        cursor: page.cursor,
        entry_count: page.item_count as usize,
    }
}

pub fn read_entry(entry: &FolderEntry) -> Value {
    match &entry.item {
        FolderItem::Folder(folder) => json!({
            "_itemType": "FOLDER",
            "id": folder.id,
            "name": folder.name,
            "totalNumberOfItems": folder.number_of_items,
        }),
        FolderItem::Playlist(playlist) => {
            let creator = (playlist.creator_id.is_some() || playlist.creator_name.is_some())
                .then(|| json!({ "id": playlist.creator_id, "name": playlist.creator_name }));
            json!({
                "uuid": playlist.uuid,
                "title": playlist.title,
                "description": playlist.description,
                "image": playlist.image,
                "duration": playlist.duration,
                "numberOfTracks": playlist.number_of_tracks,
                "numberOfVideos": playlist.number_of_videos,
                "creator": creator,
                "publicPlaylist": playlist.is_public,
            })
        }
    }
}

pub fn matches_filter(filter: LibraryFilter, item: &Value, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let contains =
        |value: Option<&str>| value.is_some_and(|text| text.to_lowercase().contains(&query));
    match filter {
        LibraryFilter::Playlists => {
            if item.text("_itemType") == Some("FOLDER") {
                return contains(item.text("name"));
            }
            contains(item.text("title"))
                || contains(item.text("description"))
                || contains(
                    item.object("creator")
                        .and_then(|creator| creator.text("name")),
                )
        }
        LibraryFilter::Albums => {
            contains(item.text("title"))
                || contains(item.object("artist").and_then(|artist| artist.text("name")))
        }
        LibraryFilter::Artists => contains(item.text("name")),
        LibraryFilter::Mixes => contains(item.text("title")) || contains(item.text("subTitle")),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{matches_filter, parse_folder_page_items, FolderPageItems};
    use crate::navigation::LibraryFilter;

    #[test]
    fn folder_pages_mix_folders_and_playlists_in_api_order() {
        let body = json!({
            "cursor": "next",
            "items": [
                { "itemType": "FOLDER", "trn": "trn:folder:abc", "name": "Chill",
                  "data": { "totalNumberOfItems": 3 } },
                { "itemType": "PLAYLIST", "data": { "uuid": "u1", "title": "P", "squareImage": "s-1" } },
                { "itemType": "PLAYLIST", "data": { "title": "no uuid" } }
            ]
        });
        let FolderPageItems { items, cursor, .. } = parse_folder_page_items(&body);
        assert_eq!(cursor.as_deref(), Some("next"));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["id"], "abc");
        assert_eq!(crate::pages::item::subtitle(&items[0], None), "3 playlists");
        assert_eq!(items[1]["image"], "s-1");
    }

    #[test]
    fn a_playlist_keeps_the_creator_its_card_names() {
        let body = json!({ "items": [
            { "itemType": "PLAYLIST", "data": { "uuid": "u1", "creator": { "id": 0 } } },
            { "itemType": "PLAYLIST", "data": { "uuid": "u2", "creator": { "id": 5, "name": "Ann" } } },
            { "itemType": "PLAYLIST", "data": { "uuid": "u3" } }
        ]});
        let FolderPageItems { items, .. } = parse_folder_page_items(&body);
        assert_eq!(
            crate::pages::item::creator_name(&items[0]).as_deref(),
            Some("TIDAL")
        );
        assert_eq!(
            crate::pages::item::creator_name(&items[1]).as_deref(),
            Some("Ann")
        );
        assert_eq!(crate::pages::item::creator_name(&items[2]), None);
    }

    #[test]
    fn filters_look_in_the_fields_each_library_type_shows() {
        let album = json!({ "title": "Discovery", "artist": { "name": "Daft Punk" } });
        assert!(matches_filter(LibraryFilter::Albums, &album, "punk"));
        assert!(!matches_filter(LibraryFilter::Albums, &album, "abba"));
        let mix = json!({ "title": "Daily", "subTitle": "Rock" });
        assert!(matches_filter(LibraryFilter::Mixes, &mix, " ROCK "));
        let folder = json!({ "_itemType": "FOLDER", "name": "Chill" });
        assert!(matches_filter(LibraryFilter::Playlists, &folder, "chi"));
        assert!(matches_filter(LibraryFilter::Artists, &json!({}), ""));
    }
}
