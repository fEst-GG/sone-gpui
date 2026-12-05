use serde_json::{json, Value};

use crate::collection::{FakeState, Reply};
use crate::request::FakeRequest;

const MAX_BATCH: usize = 20;
const ARTIST_ID: u64 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct FakeSaved {
    pub kind: String,
    pub id: String,
    pub added: u64,
}

fn make_artwork(id: u64) -> Value {
    let files: Vec<Value> = [160, 320, 640]
        .iter()
        .map(|width| {
            json!({
                "href": format!(
                    "https://resources.tidal.com/images/{id:08x}/0000/0000/0000/{id:012x}/{width}x{width}.jpg"
                ),
                "meta": { "width": width, "height": width },
            })
        })
        .collect();
    json!({ "id": format!("art-{id}"), "type": "artworks",
        "attributes": { "mediaType": "IMAGE", "files": files } })
}

fn make_reference(kind: &str, id: impl ToString) -> Value {
    json!({ "type": kind, "id": id.to_string() })
}

fn parse_number(id: &str) -> u64 {
    id.parse()
        .unwrap_or_else(|_| id.bytes().map(u64::from).sum())
}

impl FakeState {
    pub fn save_for_later(&mut self, kind: &str, id: impl ToString) {
        let id = id.to_string();
        self.unsave_for_later(kind, &id);
        let added = self.tick();
        self.saved.push(FakeSaved {
            kind: kind.into(),
            id,
            added,
        });
    }

    pub fn unsave_for_later(&mut self, kind: &str, id: &str) {
        self.saved
            .retain(|saved| !(saved.kind == kind && saved.id == id));
    }

    pub fn is_saved_for_later(&self, kind: &str, id: impl ToString) -> bool {
        let id = id.to_string();
        self.saved
            .iter()
            .any(|saved| saved.kind == kind && saved.id == id)
    }

    pub(crate) fn apply_saved(&mut self, request: &FakeRequest) -> Reply {
        match request.method.as_str() {
            "GET" => self.list_saved(request),
            "POST" | "DELETE" => self.change_saved(request),
            _ => Reply::not_found(),
        }
    }

    fn list_saved(&self, request: &FakeRequest) -> Reply {
        let mut entries = self.saved.clone();
        entries.sort_by_key(|saved| std::cmp::Reverse(saved.added));
        let offset = request.number("page[cursor]", 0);
        let page: Vec<&FakeSaved> = entries
            .iter()
            .skip(offset)
            .take(self.saved_page_size)
            .collect();
        let data: Vec<Value> = page
            .iter()
            .map(|saved| {
                json!({ "type": saved.kind, "id": saved.id,
                    "meta": { "addedAt": crate::collection::format_time(saved.added) } })
            })
            .collect();
        let mut links = json!({ "self": request.target() });
        if offset + page.len() < entries.len() {
            links["meta"] = json!({ "nextCursor": (offset + page.len()).to_string() });
        }
        let mut body = json!({ "data": data, "links": links });
        if !request.query("include").is_empty() {
            body["included"] = Value::Array(self.describe_saved(&page));
        }
        Reply::json(body)
    }

    fn describe_saved(&self, page: &[&FakeSaved]) -> Vec<Value> {
        let mut included = vec![json!({ "id": ARTIST_ID.to_string(), "type": "artists",
            "attributes": { "name": "Artist" } })];
        for saved in page {
            let number = parse_number(&saved.id);
            let cover = json!({ "data": [make_reference("artworks", format!("art-{number}"))] });
            let artists = json!({ "data": [make_reference("artists", ARTIST_ID)] });
            included.push(make_artwork(number));
            included.push(match saved.kind.as_str() {
                "albums" => json!({ "id": saved.id, "type": "albums",
                    "attributes": { "title": format!("Album {}", saved.id), "explicit": false },
                    "relationships": { "artists": artists, "coverArt": cover } }),
                "artists" => json!({ "id": saved.id, "type": "artists",
                    "attributes": { "name": format!("Artist {}", saved.id) },
                    "relationships": { "profileArt": cover } }),
                "videos" => json!({ "id": saved.id, "type": "videos",
                    "attributes": { "title": format!("Video {}", saved.id), "duration": "PT3M8S" },
                    "relationships": { "artists": artists, "thumbnailArt": cover } }),
                "playlists" => json!({ "id": saved.id, "type": "playlists",
                    "attributes": { "name": format!("Playlist {}", saved.id),
                        "playlistType": if saved.id.starts_with("mix") { "MIX" } else { "USER" },
                        "numberOfTrackItems": 3, "numberOfVideoItems": 0 },
                    "relationships": { "coverArt": cover } }),
                _ => json!({ "id": saved.id, "type": "tracks",
                    "attributes": { "title": format!("Track {}", saved.id), "duration": "PT4M6S" },
                    "relationships": { "artists": artists } }),
            });
        }
        included
    }

    fn change_saved(&mut self, request: &FakeRequest) -> Reply {
        let body: Value = serde_json::from_str(&request.body).unwrap_or_default();
        let Some(data) = body["data"]
            .as_array()
            .filter(|data| !data.is_empty() && data.len() <= MAX_BATCH)
        else {
            return Reply::error(400, json!({ "status": 400 }));
        };
        for entry in data {
            let (kind, id) = (
                entry["type"].as_str().unwrap_or_default(),
                entry["id"].as_str().unwrap_or_default(),
            );
            match request.method.as_str() {
                "POST" => self.save_for_later(kind, id),
                _ => self.unsave_for_later(kind, id),
            }
        }
        Reply::text(204, String::new())
    }

    pub(crate) fn list_tracks_with_albums(&self, request: &FakeRequest) -> Reply {
        let ids = request.query_list("filter[id]");
        let mut included = Vec::new();
        let data: Vec<Value> = ids
            .iter()
            .map(|id| {
                let album = self.track_album_id(parse_number(id));
                included.push(make_artwork(album));
                included.push(json!({ "id": album.to_string(), "type": "albums",
                    "attributes": { "title": format!("Album {album}") },
                    "relationships": { "coverArt": {
                        "data": [make_reference("artworks", format!("art-{album}"))] } } }));
                json!({ "id": id, "type": "tracks",
                    "relationships": { "albums": { "data": [make_reference("albums", album)] } } })
            })
            .collect();
        Reply::json(json!({ "data": data, "included": included }))
    }
}
