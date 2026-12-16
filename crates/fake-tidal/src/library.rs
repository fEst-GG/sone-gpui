use serde_json::{json, Value};

use crate::collection::{format_time, FakeFolder, FakePlaylist, FakeState, Reply};
use crate::request::FakeRequest;

const FOLDER_PAGE_LIMIT: usize = 50;

fn describe_entry_id(items: &[u64], index: usize) -> String {
    let occurrence = items[..index]
        .iter()
        .filter(|id| **id == items[index])
        .count();
    format!("entry-{}-{occurrence}", items[index])
}

impl FakeState {
    pub(crate) fn describe_playlist(&self, uuid: &str) -> Value {
        let playlist = self.playlists.get(uuid).cloned().unwrap_or_default();
        json!({
            "uuid": uuid,
            "title": playlist.title,
            "squareImage": format!("pl-{uuid}"),
            "description": playlist.description,
            "numberOfTracks": playlist.items.len(),
            "numberOfVideos": 0,
            "duration": 180 * playlist.items.len(),
            "lastUpdated": format_time(playlist.revision),
            "publicPlaylist": playlist.is_public,
            "sharingLevel": if playlist.is_public { "PUBLIC" } else { "PRIVATE" },
            "creator": { "id": playlist.creator_id, "name": null },
            "type": "USER",
        })
    }

    pub(crate) fn apply_playlist(
        &mut self,
        uuid: &str,
        rest: &[&str],
        request: &FakeRequest,
    ) -> Reply {
        let Some(playlist) = self.playlists.get(uuid).cloned() else {
            return Reply::not_found();
        };
        if request.method != "GET" {
            let expected_etag = request.header("if-none-match").unwrap_or_default();
            if expected_etag != playlist.revision.to_string() {
                return Reply::error(412, json!({ "status": 412, "subStatus": 7002 }));
            }
        }
        match (request.method.as_str(), rest) {
            ("GET", []) => Reply::tagged(self.describe_playlist(uuid), playlist.revision),
            ("GET", ["items"]) => {
                let items: Vec<Value> = playlist
                    .items
                    .iter()
                    .enumerate()
                    .skip(request.number("offset", 0))
                    .take(request.number("limit", 100))
                    .filter(|(_, id)| !self.unavailable_track_ids.contains(id))
                    .map(|(index, id)| {
                        let mut item = self.describe("tracks", &id.to_string());
                        item["index"] = json!(index);
                        if !self.hides_entry_ids {
                            item["itemUuid"] = json!(describe_entry_id(&playlist.items, index));
                        }
                        let is_video = self.video_ids.contains(id);
                        let kind = if is_video { "video" } else { "track" };
                        json!({ "item": item, "type": kind, "cut": null })
                    })
                    .collect();
                Reply::tagged(
                    json!({ "items": items, "totalNumberOfItems": playlist.items.len() }),
                    playlist.revision,
                )
            }
            ("GET", ["recommendations", "items"]) => {
                let items: Vec<Value> = playlist
                    .recommended
                    .iter()
                    .skip(request.number("offset", 0))
                    .take(request.number("limit", 50))
                    .map(|id| json!({ "item": self.describe("tracks", &id.to_string()), "type": "track" }))
                    .collect();
                Reply::json(json!({
                    "items": items,
                    "totalNumberOfItems": playlist.recommended.len(),
                }))
            }
            ("POST", ["items"]) => {
                let ids: Vec<u64> = request
                    .form("trackIds")
                    .split(',')
                    .filter_map(|id| id.parse().ok())
                    .collect();
                let is_duplicate = |id: &u64| playlist.items.contains(id);
                let on_dupes = request.form("onDupes");
                if on_dupes == "FAIL" && ids.iter().any(is_duplicate) {
                    return Reply::error(409, json!({ "status": 409, "subStatus": 7008 }));
                }
                let added_ids: Vec<u64> = ids
                    .into_iter()
                    .filter(|id| on_dupes == "ADD" || !is_duplicate(id))
                    .collect();
                self.edit_playlist(uuid, |p| p.items.extend(&added_ids));
                Reply::json(json!({ "addedItemIds": added_ids }))
            }
            ("DELETE", []) => {
                self.playlists.remove(uuid);
                Reply::text(204, String::new())
            }
            _ => Reply::not_found(),
        }
    }

    pub(crate) fn apply_openapi_playlist(
        &mut self,
        method: &str,
        rest: &[&str],
        request: &FakeRequest,
    ) -> Reply {
        let body: Value = serde_json::from_str(&request.body).unwrap_or_default();
        let attributes = &body["data"]["attributes"];
        let read = |key: &str| attributes[key].as_str().unwrap_or_default().to_string();
        match (method, rest) {
            ("POST", []) => {
                let revision = self.tick();
                let uuid = format!("created-{revision}");
                self.playlists.insert(
                    uuid.clone(),
                    FakePlaylist {
                        title: read("name"),
                        description: read("description"),
                        creator_id: self.user_id,
                        revision,
                        folder_id: "root".into(),
                        is_public: read("accessType") == "PUBLIC",
                        ..Default::default()
                    },
                );
                Reply::text(
                    201,
                    json!({ "data": { "id": uuid, "type": "playlists", "attributes": attributes } })
                        .to_string(),
                )
            }
            ("PATCH", [uuid]) => {
                let (title, description) = (read("name"), read("description"));
                let is_public = read("accessType") == "PUBLIC";
                self.edit_playlist(uuid, |playlist| {
                    playlist.title = title;
                    playlist.description = description;
                    playlist.is_public = is_public;
                });
                Reply::text(204, String::new())
            }
            ("DELETE", [uuid, "relationships", "items"]) => self.remove_entries(uuid, &body),
            _ => Reply::not_found(),
        }
    }

    fn remove_entries(&mut self, uuid: &str, body: &Value) -> Reply {
        let Some(playlist) = self.playlists.get(uuid) else {
            return Reply::not_found();
        };
        let mut indices = Vec::new();
        for entry in body["data"].as_array().into_iter().flatten() {
            let track_id = entry["id"].as_str().unwrap_or_default();
            let item_id = entry["meta"]["itemId"].as_str().unwrap_or_default();
            let index = (0..playlist.items.len()).find(|index| {
                playlist.items[*index].to_string() == track_id
                    && describe_entry_id(&playlist.items, *index) == item_id
            });
            let Some(index) = index else {
                return Reply::not_found();
            };
            indices.push(index);
        }
        indices.sort_unstable_by(|a, b| b.cmp(a));
        self.edit_playlist(uuid, |playlist| {
            for index in indices {
                playlist.items.remove(index);
            }
        });
        Reply::text(204, String::new())
    }

    pub(crate) fn apply_mixes(&mut self, rest: &[&str], request: &FakeRequest) -> Reply {
        let id = request.query("mixIds").to_string();
        match (request.method.as_str(), rest) {
            ("GET", []) => {
                let mut mixes = self.mixes.clone();
                mixes.sort_by_key(|(_, created)| std::cmp::Reverse(*created));
                let items: Vec<Value> = mixes
                    .iter()
                    .skip(request.number("offset", 0))
                    .take(request.number("limit", 50))
                    .map(|(id, created)| {
                        json!({
                            "id": id,
                            "title": format!("Mix {id}"),
                            "subTitle": "",
                            "mixType": "TRACK_MIX",
                            "dateAdded": format_time(*created),
                        })
                    })
                    .collect();
                Reply::json(json!({ "items": items, "cursor": null }))
            }
            ("PUT", ["add"]) => {
                let created = self.tick();
                self.mixes.push((id, created));
                Reply::json(json!({}))
            }
            ("PUT", ["remove"]) => {
                self.mixes.retain(|(entry, _)| *entry != id);
                Reply::json(json!({}))
            }
            _ => Reply::not_found(),
        }
    }

    pub(crate) fn apply_folders(&mut self, rest: &[&str], request: &FakeRequest) -> Reply {
        let trns = request.query("trns");
        match (request.method.as_str(), rest) {
            ("GET", []) => self.list_folder(request),
            ("PUT", ["create-folder"]) => {
                let id = format!("folder-{}", self.tick());
                let name = request.query("name").to_string();
                self.folders.insert(id.clone(), FakeFolder { name });
                self.move_playlists(trns, &id);
                Reply::json(json!({ "trn": format!("trn:folder:{id}") }))
            }
            ("PUT", ["rename"]) => {
                let id = request.query("trn").trim_start_matches("trn:folder:");
                if let Some(folder) = self.folders.get_mut(id) {
                    folder.name = request.query("name").to_string();
                }
                Reply::json(json!({}))
            }
            ("PUT", ["remove"]) => {
                for trn in trns.split(',') {
                    if let Some(id) = trn.strip_prefix("trn:folder:") {
                        self.folders.remove(id);
                        self.playlists.retain(|_, p| p.folder_id != id);
                    } else if let Some(uuid) = trn.strip_prefix("trn:playlist:") {
                        self.playlists.remove(uuid);
                    }
                }
                Reply::json(json!({}))
            }
            ("PUT", ["move"]) => {
                self.move_playlists(trns, request.query("folderId"));
                Reply::json(json!({}))
            }
            _ => Reply::not_found(),
        }
    }

    fn move_playlists(&mut self, trns: &str, folder_id: &str) {
        for trn in trns.split(',') {
            let uuid = trn.trim_start_matches("trn:playlist:");
            if let Some(playlist) = self.playlists.get_mut(uuid) {
                playlist.folder_id = folder_id.to_string();
            }
        }
    }

    fn list_folder(&self, request: &FakeRequest) -> Reply {
        let folder_id = request.query("folderId");
        let mut entries: Vec<Value> = Vec::new();
        if folder_id == "root" {
            entries.extend(self.folders.iter().map(|(id, folder)| {
                let count = self
                    .playlists
                    .values()
                    .filter(|p| p.folder_id == *id)
                    .count();
                json!({
                    "itemType": "FOLDER",
                    "trn": format!("trn:folder:{id}"),
                    "name": folder.name,
                    "addedAt": format_time(0),
                    "lastModifiedAt": format_time(0),
                    "parent": null,
                    "data": { "trn": format!("trn:folder:{id}"), "name": folder.name, "totalNumberOfItems": count },
                })
            }));
        }
        let mut playlists: Vec<(&String, &FakePlaylist)> = self
            .playlists
            .iter()
            .filter(|(_, playlist)| playlist.folder_id == folder_id)
            .collect();
        playlists.sort_by_key(|(_, playlist)| std::cmp::Reverse(playlist.revision));
        entries.extend(playlists.into_iter().map(|(uuid, playlist)| {
            json!({
                "itemType": "PLAYLIST",
                "trn": format!("trn:playlist:{uuid}"),
                "name": playlist.title,
                "addedAt": format_time(playlist.revision),
                "lastModifiedAt": format_time(playlist.revision),
                "parent": null,
                "data": self.describe_playlist(uuid),
            })
        }));
        let total = entries.len();
        let offset = request
            .query("cursor")
            .parse()
            .unwrap_or_else(|_| request.number("offset", 0));
        let limit = request
            .number("limit", FOLDER_PAGE_LIMIT)
            .min(FOLDER_PAGE_LIMIT);
        let end = (offset + limit).min(total);
        let page: Vec<Value> = entries.into_iter().skip(offset).take(limit).collect();
        Reply::tagged_by_content(json!({
            "items": page,
            "cursor": (end < total).then(|| end.to_string()),
            "totalNumberOfItems": total,
        }))
    }
}
