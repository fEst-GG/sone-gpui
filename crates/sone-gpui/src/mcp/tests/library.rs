use gpui_kit::{TestAppContext, VisualTestContext};
use serde_json::json;
use tidal_client::tidal_api::FavoriteKind;

use super::{
    call, connect, open_signed_out, read_error_code, read_failure, read_result, serve_page,
    ROAD_UUID,
};
use crate::collection::test_support::wait_until;
use crate::collection::Library;
use fake_tidal::Fault;

fn sync(cx: &mut VisualTestContext, is_synced: impl Fn(&Library) -> bool) {
    cx.update(|_, cx| Library::request_sync(sone_sync::SyncTrigger::Manual, cx));
    wait_until(cx, |cx| {
        cx.update(|_, cx| is_synced(Library::global(cx).read(cx)))
    });
}

fn list_ids(reply: &serde_json::Value, key: &str) -> Vec<u64> {
    let items = read_result(reply)[key].as_array().unwrap().clone();
    items
        .iter()
        .map(|item| item["id"].as_u64().unwrap())
        .collect()
}

#[gpui_kit::test]
fn favorites_are_paged_newest_first(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    for id in [5, 6, 7] {
        server.state().like("tracks", id);
    }
    server.state().like("albums", 9);
    server.state().like("artists", 3);
    sync(cx, |library| {
        library.favorite_count(FavoriteKind::Artist) == 1
    });

    let tracks = call(
        &fixture,
        "get_favorite_tracks",
        json!({ "limit": 2, "offset": 1 }),
        cx,
    );
    assert_eq!(list_ids(&tracks, "tracks"), [6, 5]);
    let page = read_result(&tracks);
    assert_eq!(
        (page["total"].clone(), page["offset"].clone()),
        (json!(3), json!(1))
    );
    let albums = call(&fixture, "get_favorite_albums", json!({}), cx);
    assert_eq!(list_ids(&albums, "albums"), [9]);
    let artists = call(&fixture, "get_favorite_artists", json!({}), cx);
    assert_eq!(
        read_result(&artists)["artists"],
        json!([{ "id": 3, "name": "artists 3" }])
    );

    let liked_reply = call(&fixture, "is_track_favorited", json!({ "track_id": 6 }), cx);
    assert_eq!(read_result(&liked_reply), json!({ "favorited": true }));
    let other_reply = call(&fixture, "is_track_favorited", json!({ "track_id": 8 }), cx);
    assert_eq!(read_result(&other_reply), json!({ "favorited": false }));
}

#[gpui_kit::test]
fn playlists_come_from_the_library_and_resolve_by_name(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    server.state().add_playlist(ROAD_UUID, "Road", &[1, 2]);
    sync(cx, |library| !library.list_own_playlists(None).is_empty());

    let playlists = call(&fixture, "get_user_playlists", json!({}), cx);
    let expectation =
        json!({ "playlists": [{ "uuid": ROAD_UUID, "title": "Road", "trackCount": 2 }] });
    assert_eq!(read_result(&playlists), expectation);

    let tracks = call(
        &fixture,
        "get_playlist_tracks",
        json!({ "playlist_name": "ROAD" }),
        cx,
    );
    assert_eq!(read_result(&tracks)["uuid"], ROAD_UUID);
    assert_eq!(list_ids(&tracks, "tracks"), [1, 2]);

    let unknown_reply = call(
        &fixture,
        "get_playlist_tracks",
        json!({ "playlist_name": "Nope" }),
        cx,
    );
    assert_eq!(read_failure(&unknown_reply), "Playlist not found: Nope");
    let neither_reply = call(&fixture, "get_playlist_tracks", json!({}), cx);
    assert_eq!(read_error_code(&neither_reply), -32602);
}

#[gpui_kit::test]
fn library_tools_need_a_signed_in_account(cx: &mut TestAppContext) {
    let (fixture, cx) = open_signed_out(cx);

    for (name, arguments) in [
        ("get_favorite_tracks", json!({})),
        ("get_user_playlists", json!({})),
        ("favorite_track", json!({ "id": 1, "action": "add" })),
        ("delete_playlist", json!({ "playlist_uuid": ROAD_UUID })),
    ] {
        let reply = call(&fixture, name, arguments, cx);
        assert_eq!(
            read_failure(&reply),
            "SONE is not signed in to TIDAL",
            "{name}"
        );
    }
}

#[gpui_kit::test]
fn tidal_error_bodies_never_reach_the_client(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    let secret = "{\"email\":\"someone@example.com\",\"sessionId\":\"s-1\"}";
    server.fail_next("GET", "/tracks/1/lyrics", Fault::Status(404, secret.into()));
    server.fail_next("GET", "/tracks/3/lyrics", Fault::Status(400, secret.into()));
    serve_page(
        &server,
        "/v1/tracks/2/lyrics",
        json!("not lyrics someone@example.com"),
    );

    let rejected_reply = call(&fixture, "get_track_lyrics", json!({ "track_id": 1 }), cx);
    let unparsable_reply = call(&fixture, "get_track_lyrics", json!({ "track_id": 2 }), cx);
    let refused_reply = call(&fixture, "get_track_lyrics", json!({ "track_id": 3 }), cx);

    assert_eq!(read_failure(&rejected_reply), "TIDAL has no such item");
    assert_eq!(
        read_failure(&unparsable_reply),
        "SONE could not complete the request"
    );
    assert_eq!(
        read_failure(&refused_reply),
        "TIDAL refused the request (status 400)"
    );
}

#[gpui_kit::test]
fn a_name_shared_by_several_playlists_asks_for_the_uuid(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    let twin = "6a7b8c9d-0e1f-4a2b-8c3d-4e5f6a7b8c9d";
    server.state().add_playlist(ROAD_UUID, "Road", &[1]);
    server.state().add_playlist(twin, "road", &[2]);
    sync(cx, |library| library.list_own_playlists(None).len() == 2);

    let arguments = json!({ "playlist_name": "Road", "track_ids": [3] });
    let reply = call(&fixture, "add_to_playlist", arguments, cx);

    let message = read_failure(&reply);
    assert!(
        message.starts_with("Several playlists are named \"Road\""),
        "{message}"
    );
    assert!(
        message.contains(ROAD_UUID) && message.contains(twin),
        "{message}"
    );
    assert!(
        message.ends_with("Pass playlist_uuid instead."),
        "{message}"
    );
    assert_eq!(server.state().playlists[ROAD_UUID].items, [1]);
    assert_eq!(server.state().playlists[twin].items, [2]);
}
