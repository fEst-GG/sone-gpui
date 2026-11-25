use serde_json::{json, Value};

use crate::pages::json::JsonExt;

#[derive(Debug, Clone, Default)]
pub struct ArtistSection {
    pub title: String,
    pub section_type: String,
    pub items: Vec<Value>,
    pub api_path: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ArtistData {
    pub name: String,
    pub picture: Option<String>,
    pub bio: Option<String>,
    pub bio_source: Option<String>,
    pub followers: Option<u64>,
    pub radio_mix_id: Option<String>,
    pub artwork_id: Option<String>,
    pub album_cover_fallback: Option<String>,
    pub top_tracks: Vec<Value>,
    pub sections: Vec<ArtistSection>,
}

fn resolve_section_type(item_type: &str) -> String {
    match item_type {
        "TRACK" => "TRACK_LIST",
        "ALBUM" => "ALBUM_LIST",
        "ARTIST" => "ARTIST_LIST",
        "PLAYLIST" => "PLAYLIST_LIST",
        "MIX" => "MIX_LIST",
        "VIDEO" => "VIDEO_LIST",
        other => other,
    }
    .to_string()
}

fn to_owned_text(value: Option<&str>) -> Option<String> {
    value.map(str::to_string)
}

fn parse_v2(page: &Value) -> ArtistData {
    let data = page.get("item").and_then(|item| item.get("data"));
    let field = |key: &str| data.and_then(|data| data.text(key));
    let biography = page
        .get("header")
        .and_then(|header| header.get("biography"));
    let mut artist = ArtistData {
        name: field("name").unwrap_or_default().to_string(),
        picture: to_owned_text(field("picture")),
        bio: to_owned_text(biography.and_then(|bio| bio.text("text"))),
        bio_source: to_owned_text(biography.and_then(|bio| bio.text("source"))),
        followers: page
            .get("header")
            .and_then(|header| header.count("followersAmount")),
        radio_mix_id: to_owned_text(
            data.and_then(|data| data.get("mixes"))
                .and_then(|mixes| mixes.text("ARTIST_MIX")),
        ),
        artwork_id: to_owned_text(field("artworkId")),
        album_cover_fallback: to_owned_text(field("selectedAlbumCoverFallback")),
        ..Default::default()
    };
    for module in page.list("items") {
        let raw_items = module.list("items");
        let Some(first_type) = raw_items.first().and_then(|item| item.text("type")) else {
            continue;
        };
        if first_type == "TRACK_CREDITS" {
            continue;
        }
        let section_type = resolve_section_type(first_type);
        let items: Vec<Value> = raw_items
            .iter()
            .map(|item| {
                let mut inner = item.get("data").unwrap_or(item).clone();
                if let (true, Some(object)) = (first_type == "VIDEO", inner.as_object_mut()) {
                    object.insert("_itemType".into(), json!("VIDEO"));
                }
                inner
            })
            .collect();
        if section_type == "TRACK_LIST" && artist.top_tracks.is_empty() {
            artist.top_tracks = items.clone();
        }
        artist.sections.push(ArtistSection {
            title: module.text("title").unwrap_or_default().to_string(),
            section_type,
            items,
            api_path: to_owned_text(module.text("viewAll")),
        });
    }
    artist
}

fn parse_v1(page: &Value) -> ArtistData {
    let mut artist = ArtistData::default();
    for row in page.list("rows") {
        for module in row.list("modules") {
            let module_type = module.text("type").unwrap_or_default();
            let title = module.text("title").unwrap_or_default();
            if module_type == "ARTIST_HEADER" {
                if let Some(header) = module.object("artist") {
                    artist.name = header.text("name").unwrap_or_default().to_string();
                    artist.picture = to_owned_text(header.text("picture"));
                    artist.radio_mix_id = to_owned_text(
                        header
                            .get("mixes")
                            .and_then(|mixes| mixes.text("ARTIST_MIX")),
                    );
                    artist.artwork_id = to_owned_text(header.text("artworkId"));
                    artist.album_cover_fallback =
                        to_owned_text(header.text("selectedAlbumCoverFallback"));
                }
                if let Some(bio) = module.object("bio") {
                    artist.bio = to_owned_text(bio.text("text"));
                    artist.bio_source = to_owned_text(bio.text("source"));
                }
                continue;
            }
            let items = module
                .get("pagedList")
                .map(|list| list.list("items"))
                .unwrap_or(&[]);
            if items.is_empty() {
                continue;
            }
            let api_path =
                to_owned_text(module.get("showMore").and_then(|more| more.text("apiPath")));
            let is_tracks = module_type == "TRACK_LIST";
            if is_tracks && artist.top_tracks.is_empty() {
                artist.top_tracks = items.to_vec();
            }
            artist.sections.push(ArtistSection {
                title: if is_tracks && title.is_empty() {
                    "Popular tracks".to_string()
                } else {
                    title.to_string()
                },
                section_type: module_type.to_string(),
                items: items.to_vec(),
                api_path,
            });
        }
    }
    artist
}

pub fn parse_artist_page(page: &Value) -> ArtistData {
    if page.get("item").is_some_and(|item| !item.is_null()) {
        parse_v2(page)
    } else {
        parse_v1(page)
    }
}

pub fn format_fans(followers: u64) -> String {
    let compact = |value: f64, suffix: &str| {
        let rounded_value = (value * 10.).round() / 10.;
        if rounded_value.fract() == 0. {
            format!("{}{suffix}", rounded_value as u64)
        } else {
            format!("{rounded_value}{suffix}")
        }
    };
    let text = match followers {
        0..=999 => followers.to_string(),
        1_000..=999_949 => compact(followers as f64 / 1_000., "K"),
        999_950..=999_949_999 => compact(followers as f64 / 1_000_000., "M"),
        _ => compact(followers as f64 / 1_000_000_000., "B"),
    };
    format!("{text} fans")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{format_fans, parse_artist_page};

    #[test]
    fn a_v2_artist_page_yields_header_fields_and_typed_sections() {
        let page = json!({
            "item": { "data": { "name": "Daft Punk", "picture": "p-1", "artworkId": "a-1",
                "selectedAlbumCoverFallback": "c-1", "mixes": { "ARTIST_MIX": "mix1" } } },
            "header": { "biography": { "text": "Bio", "source": "TiVo" }, "followersAmount": 12345 },
            "items": [
                { "title": "Popular", "viewAll": "ARTIST_TOP_TRACKS", "items": [
                    { "type": "TRACK", "data": { "id": 1, "title": "T" } } ] },
                { "title": "Credits", "items": [ { "type": "TRACK_CREDITS", "data": {} } ] },
                { "title": "Albums", "viewAll": "ARTIST_ALBUMS", "items": [
                    { "type": "ALBUM", "data": { "id": 2 } } ] },
                { "title": "Empty", "items": [] }
            ]
        });
        let artist = parse_artist_page(&page);
        assert_eq!(artist.name, "Daft Punk");
        assert_eq!(artist.radio_mix_id.as_deref(), Some("mix1"));
        assert_eq!(artist.followers, Some(12345));
        assert_eq!(artist.top_tracks.len(), 1);
        assert_eq!(artist.sections.len(), 2);
        assert_eq!(artist.sections[0].section_type, "TRACK_LIST");
        assert_eq!(artist.sections[1].section_type, "ALBUM_LIST");
        assert_eq!(
            artist.sections[1].api_path.as_deref(),
            Some("ARTIST_ALBUMS")
        );
    }

    #[test]
    fn a_v1_artist_page_reads_the_header_module_and_paged_lists() {
        let page = json!({ "rows": [{ "modules": [
            { "type": "ARTIST_HEADER", "artist": { "name": "Old", "picture": "p" },
              "bio": { "text": "Hi", "source": "S" } },
            { "type": "TRACK_LIST", "pagedList": { "items": [{ "id": 1 }] },
              "showMore": { "apiPath": "pages/x" } },
            { "type": "ALBUM_LIST", "title": "Albums", "pagedList": { "items": [{ "id": 2 }] } },
            { "type": "ALBUM_LIST", "title": "None", "pagedList": { "items": [] } }
        ]}]});
        let artist = parse_artist_page(&page);
        assert_eq!(artist.name, "Old");
        assert_eq!(artist.bio.as_deref(), Some("Hi"));
        assert_eq!(artist.sections[0].title, "Popular tracks");
        assert_eq!(artist.sections[0].api_path.as_deref(), Some("pages/x"));
        assert_eq!(artist.sections.len(), 2);
    }

    #[test]
    fn follower_counts_are_compacted_like_intl_notation() {
        assert_eq!(format_fans(950), "950 fans");
        assert_eq!(format_fans(12_345), "12.3K fans");
        assert_eq!(format_fans(2_000_000), "2M fans");
    }
}
