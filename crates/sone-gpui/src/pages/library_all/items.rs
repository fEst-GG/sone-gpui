use serde_json::{json, Value};

use crate::navigation::LibraryFilter;
use crate::pages::json::JsonExt;

pub fn parse_folder_page_items(body: &Value) -> (Vec<Value>, Option<String>) {
    let items = body
        .list("items")
        .iter()
        .filter_map(|entry| {
            let data = entry.get("data")?;
            if entry.text("itemType") == Some("FOLDER") {
                let trn = entry.text("trn").unwrap_or_default();
                return Some(json!({
                    "_itemType": "FOLDER",
                    "id": trn.trim_start_matches("trn:folder:"),
                    "name": entry.text("name").unwrap_or_default(),
                    "totalNumberOfItems": data.get("totalNumberOfItems"),
                }));
            }
            data.text("uuid")?;
            let mut playlist = data.clone();
            if let Some(image) = data.text("squareImage").filter(|id| !id.is_empty()) {
                playlist["image"] = json!(image);
            }
            Some(playlist)
        })
        .collect();
    let cursor = body
        .text("cursor")
        .filter(|cursor| !cursor.is_empty())
        .map(str::to_string);
    (items, cursor)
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

    use super::{matches_filter, parse_folder_page_items};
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
        let (items, cursor) = parse_folder_page_items(&body);
        assert_eq!(cursor.as_deref(), Some("next"));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["id"], "abc");
        assert_eq!(crate::pages::item::subtitle(&items[0], None), "3 playlists");
        assert_eq!(items[1]["image"], "s-1");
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
