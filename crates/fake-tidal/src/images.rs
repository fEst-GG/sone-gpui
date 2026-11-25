use serde_json::json;

use crate::collection::{FakeState, Reply};
use crate::request::FakeRequest;

const PNG_PREFIX: &[u8] = b"\x89PNG\r\n\x1a\n";

impl FakeState {
    pub fn album_cover_id(&self, album_id: u64) -> String {
        format!("cv-{album_id}")
    }

    pub fn track_album_id(&self, track_id: u64) -> u64 {
        let album = self
            .albums
            .iter()
            .find(|(_, album)| album.track_ids.contains(&track_id));
        album.map_or(100 + track_id.div_ceil(2), |(album_id, _)| *album_id)
    }

    pub(crate) fn read_image(&self, request: &FakeRequest) -> Reply {
        match request.path.ends_with(".jpg") {
            true => Reply::bytes(make_image_bytes(&request.path)),
            false => Reply::error(404, json!({})),
        }
    }
}

pub fn make_image_bytes(path: &str) -> Vec<u8> {
    [PNG_PREFIX, path.as_bytes()].concat()
}
