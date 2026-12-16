use fake_tidal::Fault;
use gpui_kit::{TestAppContext, VisualTestContext};
use serde_json::json;
use tidal_client::tidal_api::FavoriteKind;

use super::{
    call, connect, list_toasts, read_error_code, read_failure, read_result, serve_tracks,
    OTHER_UUID, ROAD_UUID,
};
use crate::collection::test_support::wait_until;
use crate::collection::Library;
use crate::toast::ToastKind;

fn sync_playlist(server: &fake_tidal::FakeTidal, items: &[u64], cx: &mut VisualTestContext) {
    server.state().add_playlist(ROAD_UUID, "Road", items);
    cx.update(|_, cx| Library::request_sync(sone_sync::SyncTrigger::Manual, cx));
    wait_until(cx, |cx| {
        cx.update(|_, cx| {
            !Library::global(cx)
                .read(cx)
                .list_own_playlists(None)
                .is_empty()
        })
    });
}

fn has_toast(cx: &mut VisualTestContext, kind: ToastKind, message: &str) -> bool {
    list_toasts(cx)
        .iter()
        .any(|(shown_kind, text)| *shown_kind == kind && text == message)
}

fn is_favorite(kind: FavoriteKind, id: &str, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| Library::global(cx).read(cx).is_favorite(kind, id))
}

#[gpui_kit::test]
fn likes_go_through_the_library_and_reach_the_server(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    serve_tracks(&server, &[7]);

    let add_reply = call(
        &fixture,
        "favorite_track",
        json!({ "id": 7, "action": "add" }),
        cx,
    );
    assert_eq!(read_result(&add_reply), json!({ "status": "add", "id": 7 }));
    assert!(server.state().is_liked("tracks", 7));
    assert!(is_favorite(FavoriteKind::Track, "7", cx));
    assert!(has_toast(cx, ToastKind::Success, "Added to Loved tracks"));
    let loved_reply = call(&fixture, "get_favorite_tracks", json!({}), cx);
    assert_eq!(read_result(&loved_reply)["tracks"][0]["title"], "Song 7");

    call(
        &fixture,
        "favorite_track",
        json!({ "id": 7, "action": "remove" }),
        cx,
    );
    assert!(!server.state().is_liked("tracks", 7));
    assert!(!is_favorite(FavoriteKind::Track, "7", cx));

    call(
        &fixture,
        "favorite_album",
        json!({ "id": 9, "action": "add" }),
        cx,
    );
    call(
        &fixture,
        "favorite_artist",
        json!({ "id": 3, "action": "add" }),
        cx,
    );
    assert!(server.state().is_liked("albums", 9));
    assert!(server.state().is_liked("artists", 3));
    assert!(has_toast(cx, ToastKind::Success, "Following artist"));

    let bad_reply = call(
        &fixture,
        "favorite_track",
        json!({ "id": 7, "action": "toggle" }),
        cx,
    );
    assert_eq!(read_error_code(&bad_reply), -32602);
}

#[gpui_kit::test]
fn a_rejected_like_is_undone_and_reported(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    server.fail_next("POST", "favorites/tracks", Fault::Status(500, "{}".into()));

    let reply = call(
        &fixture,
        "favorite_track",
        json!({ "id": 7, "action": "add" }),
        cx,
    );

    assert_eq!(read_failure(&reply), "Failed to update Loved tracks");
    assert!(has_toast(
        cx,
        ToastKind::Error,
        "Failed to update Loved tracks"
    ));
    wait_until(cx, |cx| !is_favorite(FavoriteKind::Track, "7", cx));
}

#[gpui_kit::test]
fn a_created_playlist_is_private_and_holds_the_tracks(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    let arguments = json!({ "name": " Gym ", "description": "Loud", "track_ids": [1, 2] });

    let reply = call(&fixture, "create_playlist", arguments, cx);

    let result = read_result(&reply);
    assert_eq!(
        (result["name"].clone(), result["trackCount"].clone()),
        (json!("Gym"), json!(2))
    );
    let uuid = result["uuid"].as_str().unwrap().to_string();
    let playlist = server.state().playlists[&uuid].clone();
    assert_eq!(
        (
            playlist.title.as_str(),
            playlist.description.as_str(),
            playlist.is_public
        ),
        ("Gym", "Loud", false)
    );
    assert_eq!(playlist.items, [1, 2]);
    assert!(has_toast(
        cx,
        ToastKind::Success,
        "Created playlist \"Gym\""
    ));
    let empty_reply = call(&fixture, "create_playlist", json!({ "name": "  " }), cx);
    assert_eq!(read_error_code(&empty_reply), -32602);
}

#[gpui_kit::test]
fn an_own_playlist_can_be_renamed_and_deleted(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    sync_playlist(&server, &[1], cx);

    let rename_reply = call(
        &fixture,
        "update_playlist",
        json!({ "playlist_uuid": ROAD_UUID, "name": "Trip" }),
        cx,
    );
    assert_eq!(read_result(&rename_reply), json!({ "status": "updated" }));
    assert_eq!(server.state().playlists[ROAD_UUID].title, "Trip");
    assert!(has_toast(
        cx,
        ToastKind::Success,
        "Updated playlist \"Trip\""
    ));
    let unchanged_reply = call(
        &fixture,
        "update_playlist",
        json!({ "playlist_uuid": ROAD_UUID }),
        cx,
    );
    assert_eq!(read_error_code(&unchanged_reply), -32602);
    let foreign_reply = call(
        &fixture,
        "update_playlist",
        json!({ "playlist_uuid": OTHER_UUID, "name": "X" }),
        cx,
    );
    assert_eq!(
        read_failure(&foreign_reply),
        format!("No playlist of yours has uuid {OTHER_UUID}")
    );

    let delete_reply = call(
        &fixture,
        "delete_playlist",
        json!({ "playlist_uuid": ROAD_UUID }),
        cx,
    );
    assert_eq!(read_result(&delete_reply), json!({ "status": "deleted" }));
    assert!(!server.state().playlists.contains_key(ROAD_UUID));
    assert!(has_toast(cx, ToastKind::Success, "Deleted \"Trip\""));
}

#[gpui_kit::test]
fn tracks_are_added_without_duplicates_and_removed_by_index(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    sync_playlist(&server, &[1, 2], cx);

    let arguments = json!({ "playlist_name": "road", "track_ids": [2, 3] });
    let add_reply = call(&fixture, "add_to_playlist", arguments, cx);
    let expectation = json!({ "uuid": ROAD_UUID, "added": 1, "skipped_duplicates": 1 });
    assert_eq!(read_result(&add_reply), expectation);
    assert_eq!(server.state().playlists[ROAD_UUID].items, [1, 2, 3]);

    let arguments = json!({ "playlist_uuid": ROAD_UUID, "index": 1 });
    let removal_reply = call(&fixture, "remove_track_from_playlist", arguments, cx);
    assert_eq!(read_result(&removal_reply), json!({ "status": "removed" }));
    assert_eq!(server.state().playlists[ROAD_UUID].items, [1, 3]);
    assert!(has_toast(
        cx,
        ToastKind::Success,
        "Removed \"tracks 2\" from playlist"
    ));

    let arguments = json!({ "playlist_uuid": ROAD_UUID, "index": 9 });
    let missing_reply = call(&fixture, "remove_track_from_playlist", arguments, cx);
    assert_eq!(
        read_failure(&missing_reply),
        format!("Playlist {ROAD_UUID} has no track at index 9")
    );
    let empty_reply = call(
        &fixture,
        "add_to_playlist",
        json!({ "playlist_uuid": ROAD_UUID, "track_ids": [] }),
        cx,
    );
    assert_eq!(read_error_code(&empty_reply), -32602);
}

#[gpui_kit::test]
fn the_index_of_a_removed_track_counts_the_unavailable_ones(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    server.state().unavailable_track_ids = vec![2];
    sync_playlist(&server, &[1, 2, 3, 4], cx);

    let arguments = json!({ "playlist_uuid": ROAD_UUID, "index": 2 });
    let removal_reply = call(&fixture, "remove_track_from_playlist", arguments, cx);
    assert_eq!(read_result(&removal_reply), json!({ "status": "removed" }));
    assert_eq!(server.state().playlists[ROAD_UUID].items, [1, 2, 4]);

    let arguments = json!({ "playlist_uuid": ROAD_UUID, "index": 1 });
    let missing_reply = call(&fixture, "remove_track_from_playlist", arguments, cx);
    assert_eq!(
        read_failure(&missing_reply),
        format!("Playlist {ROAD_UUID} has no track at index 1")
    );
    assert_eq!(server.state().playlists[ROAD_UUID].items, [1, 2, 4]);
}

#[gpui_kit::test]
fn a_track_without_an_entry_id_is_not_removed(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    server.state().hides_entry_ids = true;
    sync_playlist(&server, &[1, 2], cx);

    let arguments = json!({ "playlist_uuid": ROAD_UUID, "index": 1 });
    let reply = call(&fixture, "remove_track_from_playlist", arguments, cx);

    assert!(!read_failure(&reply).is_empty());
    assert!(server.requests_to("DELETE", "/playlists").is_empty());
    assert_eq!(server.state().playlists[ROAD_UUID].items, [1, 2]);
}

#[gpui_kit::test]
fn playlists_of_other_users_are_left_alone(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    server.state().add_playlist(OTHER_UUID, "Theirs", &[1, 2]);
    server
        .state()
        .edit_playlist(OTHER_UUID, |playlist| playlist.creator_id = 2);
    cx.update(|_, cx| Library::request_sync(sone_sync::SyncTrigger::Manual, cx));
    wait_until(cx, |cx| {
        cx.update(|_, cx| {
            !Library::global(cx)
                .read(cx)
                .list_own_playlists(None)
                .is_empty()
        })
    });

    for (name, arguments) in [
        ("delete_playlist", json!({ "playlist_uuid": OTHER_UUID })),
        (
            "remove_track_from_playlist",
            json!({ "playlist_uuid": OTHER_UUID, "index": 0 }),
        ),
        (
            "add_to_playlist",
            json!({ "playlist_uuid": OTHER_UUID, "track_ids": [3] }),
        ),
        (
            "update_playlist",
            json!({ "playlist_uuid": OTHER_UUID, "name": "Mine" }),
        ),
    ] {
        let reply = call(&fixture, name, arguments, cx);
        assert_eq!(
            read_failure(&reply),
            format!("No playlist of yours has uuid {OTHER_UUID}"),
            "{name}"
        );
    }
    let by_name_reply = call(
        &fixture,
        "add_to_playlist",
        json!({ "playlist_name": "Theirs", "track_ids": [3] }),
        cx,
    );
    assert_eq!(read_failure(&by_name_reply), "Playlist not found: Theirs");
    let playlist = server.state().playlists[OTHER_UUID].clone();
    assert_eq!(
        (playlist.title.as_str(), playlist.items),
        ("Theirs", vec![1, 2])
    );
}

#[gpui_kit::test]
fn a_playlist_whose_tracks_fail_to_add_is_reported(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    server.fail_next("POST", "/items", Fault::Status(500, "{}".into()));

    let arguments = json!({ "name": "Gym", "track_ids": [1] });
    let reply = call(&fixture, "create_playlist", arguments, cx);

    let message = read_failure(&reply);
    assert!(
        message.ends_with("but the tracks were not added: Failed to add tracks"),
        "{message}"
    );
    let uuid = message.split(' ').nth(2).unwrap().to_string();
    assert!(server.state().playlists[&uuid].items.is_empty());
    assert!(has_toast(cx, ToastKind::Error, "Failed to add tracks"));
}
