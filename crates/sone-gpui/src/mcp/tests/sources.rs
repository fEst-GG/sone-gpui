use gpui_kit::{TestAppContext, VisualTestContext};
use serde_json::json;

use super::{
    call, connect, describe_track, list_queue, play, read_error_code, read_failure, read_result,
    serve_page, Fixture, MIX_ID, NIGHT_UUID,
};
use crate::playback::ContentPrefs;

fn read_source_name(fixture: &Fixture, cx: &mut VisualTestContext) -> String {
    fixture.player.read_with(cx, |player, _| {
        player
            .source()
            .map(|source| source.name.clone())
            .unwrap_or_default()
    })
}

#[gpui_kit::test]
fn a_source_outside_the_library_is_named_for_the_player(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    server.state().add_playlist(NIGHT_UUID, "Night", &[1, 2]);
    let items = [3].map(|id| json!({ "item": describe_track(id), "type": "track" }));
    serve_page(
        &server,
        &format!("/v1/mixes/{MIX_ID}/items"),
        json!({ "items": items }),
    );

    let playlist = json!({ "source_type": "playlist", "id": NIGHT_UUID });
    let reply = call(&fixture, "play_source", playlist, cx);
    assert_eq!(read_result(&reply), json!({ "status": "playing" }));
    assert_eq!(read_source_name(&fixture, cx), "Night");

    let mix = json!({ "source_type": "mix", "id": MIX_ID });
    call(&fixture, "play_source", mix, cx);
    assert_eq!(read_source_name(&fixture, cx), "Mix");
}

#[gpui_kit::test]
fn blocked_tracks_are_reported_and_leave_shuffle_alone(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    let make_explicit_track = |id: u64| {
        let mut track = describe_track(id);
        track["explicit"] = json!(true);
        track
    };
    serve_page(&server, "/v1/tracks/1", make_explicit_track(1));
    let items = [2, 3].map(|id| json!({ "item": make_explicit_track(id), "type": "track" }));
    serve_page(
        &server,
        &format!("/v1/mixes/{MIX_ID}/items"),
        json!({ "items": items }),
    );
    let prefs = ContentPrefs {
        allow_explicit: false,
        allow_ai: true,
    };
    fixture
        .player
        .update(cx, |player, cx| player.set_content_prefs(prefs, cx));

    let play_now_reply = call(
        &fixture,
        "play_tracks",
        json!({ "track_ids": [1], "action": "play_now" }),
        cx,
    );
    let queue_reply = call(
        &fixture,
        "play_tracks",
        json!({ "track_ids": [1], "action": "queue" }),
        cx,
    );
    play(&fixture, &[5], cx);
    let play_next_reply = call(
        &fixture,
        "play_tracks",
        json!({ "track_ids": [1], "action": "play_next" }),
        cx,
    );
    let shuffle_reply = call(
        &fixture,
        "shuffle_source",
        json!({ "source_type": "mix", "id": MIX_ID }),
        cx,
    );

    let expectation =
        "Nothing could be played: the tracks are unavailable or blocked by the content settings";
    assert_eq!(read_failure(&play_now_reply), expectation);
    assert_eq!(read_failure(&queue_reply), expectation);
    assert_eq!(read_failure(&play_next_reply), expectation);
    assert_eq!(read_failure(&shuffle_reply), expectation);
    assert!(!fixture
        .player
        .read_with(cx, |player, _| player.is_shuffled()));
    assert_eq!(list_queue(&fixture, cx), (Some(5), vec![], vec![]));
}

#[gpui_kit::test]
fn ids_that_could_leave_their_path_segment_never_reach_tidal(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    server.clear_requests();

    for (name, arguments) in [
        (
            "get_playlist_tracks",
            json!({ "playlist_uuid": "../sessions?x=" }),
        ),
        (
            "play_source",
            json!({ "source_type": "playlist", "id": "../sessions?x=" }),
        ),
        (
            "shuffle_source",
            json!({ "source_type": "mix", "id": "../users/1?x=" }),
        ),
        ("delete_playlist", json!({ "playlist_uuid": "../sessions" })),
        (
            "add_to_playlist",
            json!({ "playlist_uuid": "a/b", "track_ids": [1] }),
        ),
    ] {
        let reply = call(&fixture, name, arguments, cx);
        assert_eq!(read_error_code(&reply), -32602, "{name}");
    }

    let paths: Vec<String> = server
        .requests()
        .iter()
        .map(|request| request.path.clone())
        .collect();
    assert!(
        paths
            .iter()
            .all(|path| !path.contains("sessions") && !path.contains("users/1")),
        "{paths:?}"
    );
}
