use serde_json::{json, Value};

use super::artwork::artwork_uuid;
use super::duration::iso_duration_seconds;
use super::{parse_page, read_document, SaveForLaterRef, SaveForLaterType, SavedItem, SavedKind};

fn make_artwork(id: &str, uuid_path: &str) -> Value {
    let files: Vec<Value> = [160, 320, 640]
        .iter()
        .map(|width| {
            json!({
                "href": format!("https://resources.tidal.com/images/{uuid_path}/{width}x{width}.jpg"),
                "meta": { "width": width, "height": width },
            })
        })
        .collect();
    json!({ "id": id, "type": "artworks", "attributes": { "mediaType": "IMAGE", "files": files } })
}

fn make_fixture() -> Value {
    json!({
        "links": { "meta": { "nextCursor": "next1" } },
        "data": [
            { "id": "3bf73111-66a6-4441-9605-1bfdccdf43a0", "type": "playlists", "meta": { "addedAt": "2026-12-03T13:48:04Z" } },
            { "id": "464420492", "type": "videos", "meta": { "addedAt": "2026-12-03T13:48:01Z" } },
            { "id": "0018a730b22362afee1db40a1f0d38", "type": "playlists", "meta": { "addedAt": "2026-12-03T13:47:37Z" } },
            { "id": "282500342", "type": "albums", "meta": { "addedAt": "2026-12-03T13:46:40Z" } },
            { "id": "5386709", "type": "artists", "meta": { "addedAt": "2026-12-03T13:46:33Z" } },
            { "id": "360984222", "type": "tracks", "meta": { "addedAt": "2026-12-03T13:46:26Z" } },
            { "id": "999", "type": "albums", "meta": { "addedAt": "2026-12-03T13:40:00Z" } },
        ],
        "included": [
            { "id": "3bf73111-66a6-4441-9605-1bfdccdf43a0", "type": "playlists", "attributes": { "name": "Pop: RISING (Video)", "playlistType": "EDITORIAL", "numberOfTrackItems": 0, "numberOfVideoItems": 75 }, "relationships": { "coverArt": { "data": [{ "id": "pa", "type": "artworks" }] } } },
            { "id": "464420492", "type": "videos", "attributes": { "title": "Sweat", "duration": "PT3M8S", "explicit": false }, "relationships": { "artists": { "data": [{ "id": "11250", "type": "artists" }] }, "thumbnailArt": { "data": [{ "id": "va", "type": "artworks" }] } } },
            { "id": "0018a730b22362afee1db40a1f0d38", "type": "playlists", "attributes": { "name": "Freesol", "description": "Seven Lions", "playlistType": "MIX" }, "relationships": { "coverArt": { "data": [{ "id": "ma", "type": "artworks" }] } } },
            { "id": "282500342", "type": "albums", "attributes": { "title": "The Dark Side Of The Moon (50th Anniversary) [2023 Remaster]", "explicit": true }, "relationships": { "artists": { "data": [{ "id": "9706", "type": "artists" }] }, "coverArt": { "data": [{ "id": "aa", "type": "artworks" }] } } },
            { "id": "5386709", "type": "artists", "attributes": { "name": "Halsey" }, "relationships": { "profileArt": { "data": [{ "id": "ra", "type": "artworks" }] } } },
            { "id": "360984222", "type": "tracks", "attributes": { "title": "Closer", "duration": "PT4M6S", "explicit": false }, "relationships": { "artists": { "data": [{ "id": "5386709", "type": "artists" }, { "id": "4818468", "type": "artists" }] }, "albums": { "data": [{ "id": "77", "type": "albums" }] } } },
            { "id": "77", "type": "albums", "attributes": { "title": "Closer" }, "relationships": { "coverArt": { "data": [{ "id": "ta", "type": "artworks" }] } } },
            { "id": "11250", "type": "artists", "attributes": { "name": "Melanie C" } },
            { "id": "9706", "type": "artists", "attributes": { "name": "Pink Floyd" } },
            { "id": "4818468", "type": "artists", "attributes": { "name": "The Chainsmokers" } },
            make_artwork("pa", "aa11aa11/bbbb/cccc/dddd/eeeeeeeeeeee"),
            make_artwork("va", "f00a6b6b/bca6/4d2a/8a78/5e143fb9b848"),
            make_artwork("ma", "11111111/2222/3333/4444/555555555555"),
            make_artwork("aa", "a1a1a1a1/b2b2/c3c3/d4d4/e5e5e5e5e5e5"),
            make_artwork("ra", "abcdabcd/abcd/abcd/abcd/abcdabcdabcd"),
            make_artwork("ta", "99999999/8888/7777/6666/555555555555"),
        ],
    })
}

fn parse_items(doc: Value) -> Vec<SavedItem> {
    parse_page(read_document(doc)).items
}

fn find_by_kind(kind: SavedKind) -> SavedItem {
    parse_items(make_fixture())
        .into_iter()
        .find(|item| item.kind == kind)
        .unwrap()
}

fn parse_resources(data: Value, included: Value) -> Vec<SavedItem> {
    parse_items(json!({ "data": data, "included": included }))
}

fn make_entry(resource_type: &str, id: &str) -> Value {
    json!({ "id": id, "type": resource_type, "meta": { "addedAt": "2026-12-03T00:00:00Z" } })
}

#[test]
fn a_page_parses_one_of_each_kind_in_order_with_its_cursor() {
    let page = parse_page(read_document(make_fixture()));
    let kinds: Vec<SavedKind> = page.items.iter().map(|item| item.kind).collect();
    assert_eq!(
        kinds,
        [
            SavedKind::Playlist,
            SavedKind::Video,
            SavedKind::Mix,
            SavedKind::Album,
            SavedKind::Artist,
            SavedKind::Track,
        ]
    );
    assert_eq!(page.next_cursor.as_deref(), Some("next1"));
    assert_eq!(page.items[0].added_at, "2026-12-03T13:48:04Z");
}

#[test]
fn an_entry_without_an_included_resource_is_skipped() {
    let items = parse_items(make_fixture());
    assert!(!items
        .iter()
        .any(|item| item.reference == SaveForLaterRef::new(SaveForLaterType::Album, "999")));
}

#[test]
fn the_fields_of_every_kind_land_in_the_card_shape() {
    let album = find_by_kind(SavedKind::Album).raw;
    assert_eq!(album["id"], 282500342);
    assert_eq!(album["cover"], "a1a1a1a1-b2b2-c3c3-d4d4-e5e5e5e5e5e5");
    assert_eq!(album["artists"][0]["name"], "Pink Floyd");
    assert_eq!(album["explicit"], true);

    let track = find_by_kind(SavedKind::Track).raw;
    assert_eq!(track["duration"], 246);
    assert_eq!(
        track["album"]["cover"],
        "99999999-8888-7777-6666-555555555555"
    );
    assert_eq!(track["artists"][1]["name"], "The Chainsmokers");

    let mix = find_by_kind(SavedKind::Mix).raw;
    assert_eq!(mix["mixId"], "0018a730b22362afee1db40a1f0d38");
    assert_eq!(mix["subTitle"], "Seven Lions");
    assert!(mix["images"]["SMALL"]["url"]
        .as_str()
        .unwrap()
        .ends_with("/320x320.jpg"));
    assert!(mix["images"]["MEDIUM"]["url"]
        .as_str()
        .unwrap()
        .ends_with("/640x640.jpg"));

    let playlist = find_by_kind(SavedKind::Playlist).raw;
    assert_eq!(playlist["creator"], json!({ "id": 0, "name": "TIDAL" }));
    assert_eq!(playlist["numberOfVideos"], 75);

    assert_eq!(
        find_by_kind(SavedKind::Artist).raw["picture"],
        "abcdabcd-abcd-abcd-abcd-abcdabcdabcd"
    );

    let video = find_by_kind(SavedKind::Video).raw;
    assert_eq!(video["imageId"], "f00a6b6b-bca6-4d2a-8a78-5e143fb9b848");
    assert_eq!(video["duration"], 188);
    assert_eq!(video["artist"]["name"], "Melanie C");
    assert_eq!(video["itemType"], "video");
}

#[test]
fn a_track_whose_album_is_not_included_keeps_no_album() {
    let items = parse_resources(
        json!([make_entry("tracks", "1")]),
        json!([{ "id": "1", "type": "tracks", "attributes": { "title": "T", "duration": "PT1M" },
            "relationships": { "albums": { "data": [{ "id": "2", "type": "albums" }] } } }]),
    );
    assert_eq!(items.len(), 1);
    assert!(items[0].raw.get("album").is_none());
}

#[test]
fn an_artist_without_art_and_a_mix_without_a_cover_are_kept() {
    let artists = parse_resources(
        json!([make_entry("artists", "3")]),
        json!([{ "id": "3", "type": "artists", "attributes": { "name": "A" } }]),
    );
    assert!(artists[0].raw.get("picture").is_none());
    let mixes = parse_resources(
        json!([make_entry("playlists", "abc")]),
        json!([{ "id": "abc", "type": "playlists", "attributes": { "name": "M", "playlistType": "MIX" } }]),
    );
    assert_eq!(mixes[0].kind, SavedKind::Mix);
    assert!(mixes[0].raw.get("images").is_none());
}

#[test]
fn an_empty_page_and_a_non_numeric_album_id_yield_nothing() {
    assert!(parse_resources(json!([]), json!([])).is_empty());
    let items = parse_resources(
        json!([make_entry("albums", "x1")]),
        json!([{ "id": "x1", "type": "albums", "attributes": { "title": "X" } }]),
    );
    assert!(items.is_empty());
}

#[test]
fn a_playlist_keeps_its_description() {
    let items = parse_resources(
        json!([make_entry("playlists", "u1")]),
        json!([{ "id": "u1", "type": "playlists", "attributes": { "name": "P", "description": "Desc", "playlistType": "USER" } }]),
    );
    assert_eq!(items[0].raw["description"], "Desc");
}

#[test]
fn an_image_artwork_and_the_first_parsable_href_win() {
    let items = parse_resources(
        json!([make_entry("albums", "5")]),
        json!([
            { "id": "5", "type": "albums", "attributes": { "title": "A" },
              "relationships": { "coverArt": { "data": [{ "id": "vid", "type": "artworks" }, { "id": "img", "type": "artworks" }] } } },
            { "id": "vid", "type": "artworks", "attributes": { "mediaType": "VIDEO", "files": [
                { "href": "https://resources.tidal.com/videos/11111111/2222/3333/4444/555555555555/80x80.mp4", "meta": { "width": 80 } }] } },
            { "id": "img", "type": "artworks", "attributes": { "mediaType": "IMAGE", "files": [
                { "href": "https://example.com/tiny.jpg", "meta": { "width": 80 } },
                { "href": "https://resources.tidal.com/images/a1a1a1a1/b2b2/c3c3/d4d4/e5e5e5e5e5e5/320x320.jpg", "meta": { "width": 320 } }] } },
        ]),
    );
    assert_eq!(
        items[0].raw["cover"],
        "a1a1a1a1-b2b2-c3c3-d4d4-e5e5e5e5e5e5"
    );
}

#[test]
fn durations_are_read_from_iso_strings() {
    assert_eq!(iso_duration_seconds("PT4M6S"), 246);
    assert_eq!(iso_duration_seconds("PT1H2M3S"), 3723);
    assert_eq!(iso_duration_seconds("PT42M56S"), 2576);
    assert_eq!(iso_duration_seconds("P1DT1S"), 86401);
    assert_eq!(iso_duration_seconds("PT1.5S"), 2);
    for malformed in ["", "4M", "PT4X", "PTM", "PT1M1H", "PT1S1S"] {
        assert_eq!(iso_duration_seconds(malformed), 0, "{malformed}");
    }
}

#[test]
fn an_image_uuid_is_read_from_a_sized_artwork_href() {
    assert_eq!(
        artwork_uuid(
            "https://resources.tidal.com/images/f00a6b6b/bca6/4d2a/8a78/5e143fb9b848/320x320.jpg"
        )
        .as_deref(),
        Some("f00a6b6b-bca6-4d2a-8a78-5e143fb9b848")
    );
    assert_eq!(
        artwork_uuid("https://x/images/a/b/c/d/e/80x80.jpg?v=1#f").as_deref(),
        Some("a-b-c-d-e")
    );
    assert_eq!(artwork_uuid("https://example.com/x.jpg"), None);
    assert_eq!(artwork_uuid("https://x/images/a/b/c/d/80x80.jpg"), None);
}
