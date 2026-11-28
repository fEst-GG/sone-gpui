use gpui_kit::TestAppContext;
use serde_json::json;

use super::{
    call, connect, describe_track, read_error_code, read_failure, read_result, serve_page,
};

fn summarize(id: u64) -> serde_json::Value {
    json!({
        "id": id,
        "title": format!("Song {id}"),
        "artist": "Artist",
        "album": "Album 9",
        "durationSeconds": 200,
    })
}

#[gpui_kit::test]
fn search_returns_sanitized_tracks_albums_artists_and_playlists(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    serve_page(
        &server,
        "/v2/search",
        json!({
            "tracks": { "items": [describe_track(1)] },
            "albums": { "items": [{
                "id": 9,
                "title": "Album 9",
                "artist": { "id": 3, "name": "Artist" },
                "numberOfTracks": 12,
                "releaseDate": "2001-05-01",
                "upc": "0001",
            }] },
            "artists": { "items": [{ "id": 3, "name": "Artist", "picture": "p-q" }] },
            "playlists": { "items": [{ "uuid": "list", "title": "Mix", "numberOfTracks": 4 }] },
        }),
    );

    let reply = call(
        &fixture,
        "search_tracks",
        json!({ "query": "air", "limit": 5 }),
        cx,
    );

    let expectation = json!({
        "tracks": [summarize(1)],
        "albums": [{
            "id": 9,
            "title": "Album 9",
            "artist": "Artist",
            "trackCount": 12,
            "releaseYear": 2001,
        }],
        "artists": [{ "id": 3, "name": "Artist" }],
        "playlists": [{ "uuid": "list", "title": "Mix", "trackCount": 4 }],
    });
    assert_eq!(read_result(&reply), expectation);
    let empty_reply = call(&fixture, "search_tracks", json!({ "query": "  " }), cx);
    assert_eq!(read_error_code(&empty_reply), -32602);
}

#[gpui_kit::test]
fn track_radio_follows_the_track_mix(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    let mut seed = describe_track(1);
    seed["mixes"] = json!({ "TRACK_MIX": "mix-1" });
    serve_page(&server, "/v1/tracks/1", seed);
    serve_page(&server, "/v1/tracks/2", describe_track(2));
    let items = [2, 3, 4].map(|id| json!({ "item": describe_track(id), "type": "track" }));
    serve_page(&server, "/v1/mixes/mix-1/items", json!({ "items": items }));

    let reply = call(
        &fixture,
        "get_track_radio",
        json!({ "track_id": 1, "limit": 2 }),
        cx,
    );
    assert_eq!(
        read_result(&reply),
        json!({ "tracks": [summarize(2), summarize(3)] })
    );

    let mixless_reply = call(&fixture, "get_track_radio", json!({ "track_id": 2 }), cx);
    assert_eq!(
        read_failure(&mixless_reply),
        "No track radio is available for track 2"
    );
}

#[gpui_kit::test]
fn artist_and_album_tracks_come_from_the_catalog(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    let top_tracks = [5, 6].map(describe_track);
    serve_page(
        &server,
        "/v1/artists/3/toptracks",
        json!({ "items": top_tracks }),
    );
    server.state().album_tracks.insert(77, vec![1, 2]);

    let artist_reply = call(
        &fixture,
        "get_artist_top_tracks",
        json!({ "artist_id": 3 }),
        cx,
    );
    assert_eq!(
        read_result(&artist_reply),
        json!({ "tracks": [summarize(5), summarize(6)] })
    );
    let album_reply = call(&fixture, "get_album_tracks", json!({ "album_id": 77 }), cx);
    let titles: Vec<String> = read_result(&album_reply)["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|track| track["title"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(titles, ["tracks 1", "tracks 2"]);

    server.state().album_tracks.insert(78, (1..=150).collect());
    let long_album_reply = call(&fixture, "get_album_tracks", json!({ "album_id": 78 }), cx);
    assert_eq!(
        read_result(&long_album_reply)["tracks"]
            .as_array()
            .unwrap()
            .len(),
        150
    );
}

#[gpui_kit::test]
fn lyrics_drop_the_provider_fields(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    serve_page(
        &server,
        "/v1/tracks/1/lyrics",
        json!({
            "trackId": 1,
            "lyricsProvider": "Provider",
            "providerCommontrackId": "c-1",
            "providerLyricsId": "l-1",
            "lyrics": "Line one",
            "subtitles": "[00:01.00] Line one",
            "isRightToLeft": false,
        }),
    );

    let reply = call(&fixture, "get_track_lyrics", json!({ "track_id": 1 }), cx);

    let expectation = json!({
        "lyrics": "Line one",
        "subtitles": "[00:01.00] Line one",
        "isRightToLeft": false,
    });
    assert_eq!(read_result(&reply), expectation);
    let missing_reply = call(&fixture, "get_track_lyrics", json!({ "track_id": 2 }), cx);
    assert!(!read_failure(&missing_reply).is_empty());
}
