use serde_json::json;

use super::has_any_results;

#[test]
fn a_response_with_only_empty_lists_has_no_results() {
    let empty = json!({ "tracks": [], "albums": [], "artists": [], "playlists": [], "videos": [] });
    assert!(!has_any_results(&empty));
    let with_video = json!({ "tracks": [], "videos": [{ "id": 1 }] });
    assert!(has_any_results(&with_video));
}
