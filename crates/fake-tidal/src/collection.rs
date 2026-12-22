use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

use serde_json::{json, Value};

use crate::clients::FakeClient;
use crate::media::{FakeAlbum, FakeMedia};
use crate::request::FakeRequest;
use crate::saved::FakeSaved;

pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) body: Vec<u8>,
    pub(crate) etag: Option<String>,
}

impl Reply {
    pub(crate) fn json(value: Value) -> Self {
        Self::text(200, value.to_string())
    }

    pub(crate) fn bytes(body: Vec<u8>) -> Self {
        Self {
            status: 200,
            body,
            etag: None,
        }
    }

    pub(crate) fn text(status: u16, body: String) -> Self {
        Self {
            status,
            body: body.into_bytes(),
            etag: None,
        }
    }

    pub(crate) fn error(status: u16, value: Value) -> Self {
        Self::text(status, value.to_string())
    }

    pub(crate) fn not_found() -> Self {
        Self::error(404, json!({ "status": 404 }))
    }

    pub(crate) fn tagged(value: Value, etag: impl ToString) -> Self {
        Self {
            etag: Some(etag.to_string()),
            ..Self::json(value)
        }
    }

    pub(crate) fn tagged_by_content(value: Value) -> Self {
        let mut hasher = DefaultHasher::new();
        value.to_string().hash(&mut hasher);
        Self::tagged(value, hasher.finish())
    }

    pub(crate) fn revalidate(self, request: &FakeRequest) -> Self {
        let is_unchanged = request.method == "GET"
            && self.etag.is_some()
            && self.etag.as_deref() == request.header("if-none-match");
        if is_unchanged {
            Self::text(304, String::new())
        } else {
            self
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FakePlaylist {
    pub title: String,
    pub description: String,
    pub creator_id: u64,
    pub items: Vec<u64>,
    pub recommended: Vec<u64>,
    pub revision: u64,
    pub folder_id: String,
    pub is_public: bool,
}

#[derive(Debug, Clone, Default)]
pub struct FakeFolder {
    pub name: String,
}

pub struct FakeState {
    pub user_id: u64,
    pub access_token: String,
    pub refresh_token: String,
    pub refresh_count: usize,
    pub clock: u64,
    pub favorites: BTreeMap<String, Vec<(String, u64)>>,
    pub unlisted_kind: Option<String>,
    pub video_ids: Vec<u64>,
    pub unavailable_track_ids: Vec<u64>,
    pub hides_entry_ids: bool,
    pub mixes: Vec<(String, u64)>,
    pub saved: Vec<FakeSaved>,
    pub saved_page_size: usize,
    pub album_tracks: BTreeMap<u64, Vec<u64>>,
    pub playlists: BTreeMap<String, FakePlaylist>,
    pub folders: BTreeMap<String, FakeFolder>,
    pub albums: BTreeMap<u64, FakeAlbum>,
    pub pages: BTreeMap<String, Value>,
    pub media: BTreeMap<u64, FakeMedia>,
    pub media_token: String,
    pub origin: String,
    pub session_id: Option<String>,
    pub socket_url: String,
    pub clients: Vec<FakeClient>,
    pub session_client_id: u64,
}

impl Default for FakeState {
    fn default() -> Self {
        Self {
            user_id: 1,
            access_token: "token-0".into(),
            refresh_token: "refresh".into(),
            refresh_count: 0,
            clock: 0,
            favorites: BTreeMap::new(),
            unlisted_kind: None,
            video_ids: Vec::new(),
            unavailable_track_ids: Vec::new(),
            hides_entry_ids: false,
            mixes: Vec::new(),
            saved: Vec::new(),
            saved_page_size: 20,
            album_tracks: BTreeMap::new(),
            playlists: BTreeMap::new(),
            folders: BTreeMap::new(),
            albums: BTreeMap::new(),
            pages: BTreeMap::new(),
            media: BTreeMap::new(),
            media_token: "t0".into(),
            origin: String::new(),
            session_id: Some("own-session".into()),
            socket_url: String::new(),
            clients: vec![FakeClient {
                id: 501,
                name: "1_1_SONE".into(),
                ..FakeClient::default()
            }],
            session_client_id: 501,
        }
    }
}

impl FakeState {
    pub(crate) fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    pub fn like(&mut self, kind: &str, id: impl ToString) {
        let created = self.tick();
        let entries = self.favorites.entry(kind.to_string()).or_default();
        let id = id.to_string();
        entries.retain(|(entry, _)| *entry != id);
        entries.push((id, created));
    }

    pub fn unlike(&mut self, kind: &str, id: impl ToString) {
        let id = id.to_string();
        if let Some(entries) = self.favorites.get_mut(kind) {
            entries.retain(|(entry, _)| *entry != id);
        }
    }

    pub fn is_liked(&self, kind: &str, id: impl ToString) -> bool {
        let id = id.to_string();
        self.favorites
            .get(kind)
            .is_some_and(|entries| entries.iter().any(|(entry, _)| *entry == id))
    }

    pub fn add_playlist(&mut self, uuid: &str, title: &str, items: &[u64]) {
        let revision = self.tick();
        self.playlists.insert(
            uuid.into(),
            FakePlaylist {
                title: title.into(),
                creator_id: self.user_id,
                items: items.to_vec(),
                revision,
                folder_id: "root".into(),
                ..Default::default()
            },
        );
    }

    pub fn edit_playlist(&mut self, uuid: &str, edit: impl FnOnce(&mut FakePlaylist)) {
        let revision = self.tick();
        if let Some(playlist) = self.playlists.get_mut(uuid) {
            edit(playlist);
            playlist.revision = revision;
        }
    }

    pub(crate) fn refresh_tokens(&mut self, request: &FakeRequest) -> Reply {
        if request.form("refresh_token") != self.refresh_token {
            return Reply::error(400, json!({ "error": "invalid_grant" }));
        }
        self.refresh_count += 1;
        self.access_token = format!("token-{}", self.refresh_count);
        Reply::json(json!({
            "access_token": self.access_token,
            "expires_in": 3600,
            "token_type": "Bearer",
        }))
    }

    pub(crate) fn apply(&mut self, request: &FakeRequest) -> Reply {
        let path = request.path.clone();
        let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
        match (request.method.as_str(), segments.as_slice()) {
            ("GET", ["v1", "sessions"]) => Reply::json(json!({
                "userId": self.user_id,
                "countryCode": "DE",
                "sessionId": self.session_id,
                "client": self.describe_session_client(),
            })),
            ("POST", ["v1", "rt", "connect"]) => Reply::json(json!({ "url": self.socket_url })),
            (method, ["v1", "users", _, "clients", rest @ ..]) => {
                self.apply_clients(method, rest, request)
            }
            ("GET", ["v1", "users", _, "favorites", "ids"]) => self.list_favorite_ids(),
            ("GET", ["v1", "users", _, "favorites", kind]) => self.list_favorites(kind, request),
            ("POST", ["v1", "users", _, "favorites", kind]) => self.add_favorites(kind, request),
            ("DELETE", ["v1", "users", _, "favorites", kind, id]) => {
                self.unlike(kind, id);
                Reply::text(200, String::new())
            }
            (_, ["v2", "favorites", "mixes", rest @ ..]) => self.apply_mixes(rest, request),
            (_, ["v1", "playlists", uuid, rest @ ..]) => self.apply_playlist(uuid, rest, request),
            ("GET", ["v1", "albums", id, rest @ ..]) => self.apply_album(id, rest, request),
            ("GET", ["openapi", "trackManifests", id]) => self.describe_manifest(id, request),
            ("GET", ["openapi", "tracks"]) => self.list_tracks_with_albums(request),
            (_, ["openapi", "userCollectionSaveForLaters", "me", "relationships", "items"]) => {
                self.apply_saved(request)
            }
            (method, ["openapi", "playlists", rest @ ..]) => {
                self.apply_openapi_playlist(method, rest, request)
            }
            (_, ["v2", "my-collection", "playlists", "folders", rest @ ..]) => {
                self.apply_folders(rest, request)
            }
            ("GET", _) if self.pages.contains_key(&path) => Reply::json(self.pages[&path].clone()),
            _ => Reply::not_found(),
        }
    }

    fn list_favorite_ids(&self) -> Reply {
        let ids = |kind: &str| -> Vec<String> {
            let entries = self.favorites.get(kind);
            let mut ids: Vec<String> = entries
                .into_iter()
                .flatten()
                .map(|(id, _)| id.clone())
                .collect();
            ids.sort();
            ids
        };
        let mut body = json!({
            "TRACK": ids("tracks"),
            "ALBUM": ids("albums"),
            "ARTIST": ids("artists"),
            "PLAYLIST": ids("playlists"),
            "VIDEO": ids("videos"),
        });
        if let (Some(kind), Some(fields)) = (&self.unlisted_kind, body.as_object_mut()) {
            fields.remove(kind);
        }
        Reply::tagged_by_content(body)
    }

    pub(crate) fn list_album_tracks(&self, ids: &[u64], request: &FakeRequest) -> Reply {
        let limit = request.number("limit", 100);
        let items: Vec<Value> = ids
            .iter()
            .skip(request.number("offset", 0))
            .take(limit)
            .filter(|id| !self.unavailable_track_ids.contains(id))
            .map(|id| self.describe("tracks", &id.to_string()))
            .collect();
        Reply::tagged_by_content(json!({
            "items": items,
            "totalNumberOfItems": ids.len(),
            "offset": request.number("offset", 0),
            "limit": limit,
        }))
    }

    fn list_favorites(&self, kind: &str, request: &FakeRequest) -> Reply {
        let limit = request.number("limit", 10);
        if kind == "videos" && limit > 100 {
            return Reply::error(400, json!({ "status": 400 }));
        }
        let mut entries = self.favorites.get(kind).cloned().unwrap_or_default();
        entries.sort_by_key(|(_, created)| std::cmp::Reverse(*created));
        let items: Vec<Value> = entries
            .iter()
            .skip(request.number("offset", 0))
            .take(limit)
            .filter(|(id, _)| !self.is_unavailable(kind, id))
            .map(|(id, created)| {
                json!({ "created": format_time(*created), "item": self.describe(kind, id) })
            })
            .collect();
        Reply::tagged_by_content(json!({
            "items": items,
            "totalNumberOfItems": entries.len(),
            "offset": request.number("offset", 0),
            "limit": limit,
        }))
    }

    fn is_unavailable(&self, kind: &str, id: &str) -> bool {
        let track_id = id.parse::<u64>().unwrap_or_default();
        kind == "tracks" && self.unavailable_track_ids.contains(&track_id)
    }

    pub(crate) fn describe(&self, kind: &str, id: &str) -> Value {
        let number = id.parse::<u64>().unwrap_or_default();
        match kind {
            "playlists" => self.describe_playlist(id),
            "artists" => json!({ "id": number, "name": format!("artists {id}") }),
            _ => {
                let album_id = self.track_album_id(number);
                json!({
                    "id": number,
                    "title": format!("{kind} {id}"),
                    "duration": 180,
                    "artist": { "id": 1, "name": "Artist" },
                    "album": {
                        "id": album_id,
                        "title": format!("Album {album_id}"),
                        "cover": self.album_cover_id(album_id),
                    },
                })
            }
        }
    }

    fn add_favorites(&mut self, kind: &str, request: &FakeRequest) -> Reply {
        let field = match kind {
            "videos" => "videoIds",
            "playlists" => "uuid",
            "albums" => "albumId",
            "artists" => "artistId",
            _ => "trackId",
        };
        let ids = request.form(field);
        if ids.is_empty() {
            return Reply::error(400, json!({ "status": 400 }));
        }
        for id in ids.split(',') {
            self.like(kind, id);
        }
        Reply::text(200, String::new())
    }
}

pub(crate) fn format_time(ticks: u64) -> String {
    format!(
        "2026-01-01T{:02}:{:02}:{:02}.000+0000",
        ticks / 3600,
        ticks / 60 % 60,
        ticks % 60
    )
}
