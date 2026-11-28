use gpui_kit::{TestAppContext, VisualTestContext};
use serde_json::json;

use super::{
    call, connect, list_queue, make_tracks, play, read_error_code, read_failure, read_result,
    serve_tracks,
};
use crate::playback::Repeat;

#[gpui_kit::test]
fn now_playing_follows_the_player(cx: &mut TestAppContext) {
    let (fixture, _server, cx) = connect(cx);
    let idle_reply = call(&fixture, "get_now_playing", json!({}), cx);
    assert_eq!(read_result(&idle_reply), json!({ "nowPlaying": null }));

    play(&fixture, &[1, 2, 3], cx);
    let playing_reply = call(&fixture, "get_now_playing", json!({}), cx);
    let expectation = json!({ "nowPlaying": {
        "trackId": 1,
        "title": "Song 1",
        "artist": "Artist",
        "album": "Album 9",
        "durationSeconds": 200,
        "positionSeconds": 42,
        "isPlaying": true,
    }});
    assert_eq!(read_result(&playing_reply), expectation);

    fixture.player.update(cx, |player, cx| player.play_next(cx));
    let next_reply = call(&fixture, "get_now_playing", json!({}), cx);
    assert_eq!(read_result(&next_reply)["nowPlaying"]["trackId"], 2);
}

#[gpui_kit::test]
fn the_queue_lists_upcoming_tracks_up_to_the_limit(cx: &mut TestAppContext) {
    let (fixture, _server, cx) = connect(cx);
    play(&fixture, &[1, 2, 3, 4], cx);
    fixture
        .player
        .update(cx, |player, cx| player.add_to_queue(make_tracks(&[9]), cx));

    let reply = call(&fixture, "get_queue", json!({ "limit": 2 }), cx);

    let expectation = json!({
        "queue": [
            { "id": 9, "title": "Song 9", "artist": "Artist" },
            { "id": 2, "title": "Song 2", "artist": "Artist" },
        ],
        "total": 4,
    });
    assert_eq!(read_result(&reply), expectation);
}

#[gpui_kit::test]
fn play_tracks_plays_queues_and_inserts_the_fetched_tracks(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    serve_tracks(&server, &[1, 2, 5, 6]);

    let reply = call(
        &fixture,
        "play_tracks",
        json!({ "track_ids": [1, 2], "action": "play_now" }),
        cx,
    );
    assert_eq!(
        read_result(&reply),
        json!({ "status": "play_now", "trackCount": 2 })
    );
    assert_eq!(list_queue(&fixture, cx), (Some(1), vec![], vec![2]));

    call(
        &fixture,
        "play_tracks",
        json!({ "track_ids": [5], "action": "queue" }),
        cx,
    );
    call(
        &fixture,
        "play_tracks",
        json!({ "track_ids": [6], "action": "play_next" }),
        cx,
    );

    assert_eq!(list_queue(&fixture, cx), (Some(1), vec![6, 5], vec![2]));
}

#[gpui_kit::test]
fn play_tracks_rejects_bad_arguments_and_unknown_tracks(cx: &mut TestAppContext) {
    let (fixture, _server, cx) = connect(cx);
    for arguments in [
        json!({ "track_ids": [], "action": "play_now" }),
        json!({ "track_ids": [1], "action": "later" }),
        json!({ "track_ids": [1], "action": "queue", "volume": 1 }),
        json!({ "action": "queue" }),
    ] {
        let reply = call(&fixture, "play_tracks", arguments.clone(), cx);
        assert_eq!(read_error_code(&reply), -32602, "{arguments}");
    }

    let reply = call(
        &fixture,
        "play_tracks",
        json!({ "track_ids": [404], "action": "queue" }),
        cx,
    );
    assert_eq!(read_failure(&reply), "None of the tracks could be loaded");
    assert_eq!(list_queue(&fixture, cx), (None, vec![], vec![]));
}

#[gpui_kit::test]
fn play_source_starts_an_album_and_shuffle_source_turns_shuffle_on(cx: &mut TestAppContext) {
    let (fixture, server, cx) = connect(cx);
    server.state().album_tracks.insert(77, vec![1, 2, 3]);

    let reply = call(
        &fixture,
        "play_source",
        json!({ "source_type": "album", "id": "77" }),
        cx,
    );
    assert_eq!(read_result(&reply), json!({ "status": "playing" }));
    assert_eq!(list_queue(&fixture, cx), (Some(1), vec![], vec![2, 3]));
    let source = fixture
        .player
        .read_with(cx, |player, _| player.source().cloned().unwrap());
    assert_eq!((source.kind.as_str(), source.id.as_str()), ("album", "77"));

    let reply = call(
        &fixture,
        "shuffle_source",
        json!({ "source_type": "album", "id": "77" }),
        cx,
    );
    assert_eq!(read_result(&reply), json!({ "status": "shuffling" }));
    assert!(fixture
        .player
        .read_with(cx, |player, _| player.is_shuffled()));

    let bad_id_reply = call(
        &fixture,
        "play_source",
        json!({ "source_type": "album", "id": "x" }),
        cx,
    );
    assert_eq!(read_error_code(&bad_id_reply), -32602);
    let bad_type_reply = call(
        &fixture,
        "play_source",
        json!({ "source_type": "video", "id": "1" }),
        cx,
    );
    assert_eq!(read_error_code(&bad_type_reply), -32602);
}

#[gpui_kit::test]
fn the_controls_drive_the_player(cx: &mut TestAppContext) {
    let (fixture, _server, cx) = connect(cx);
    let idle_reply = call(&fixture, "pause", json!({}), cx);
    assert_eq!(read_failure(&idle_reply), "Nothing is playing");
    let skip_reply = call(&fixture, "skip_next", json!({}), cx);
    assert_eq!(read_failure(&skip_reply), "Nothing is playing");
    play(&fixture, &[1, 2, 3, 4], cx);
    let read = |cx: &mut VisualTestContext| {
        fixture.player.read_with(cx, |player, _| {
            (
                player.is_playing(),
                player.volume(),
                player.repeat(),
                player.is_shuffled(),
            )
        })
    };

    call(&fixture, "pause", json!({}), cx);
    assert!(!read(cx).0);
    call(&fixture, "resume", json!({}), cx);
    assert!(read(cx).0);
    call(&fixture, "set_volume", json!({ "level": 0.25 }), cx);
    call(&fixture, "set_repeat", json!({ "mode": "one" }), cx);
    assert_eq!(read(cx), (true, 0.25, Repeat::One, false));

    call(&fixture, "skip_next", json!({}), cx);
    assert_eq!(list_queue(&fixture, cx), (Some(2), vec![], vec![3, 4]));
    let removal_reply = call(&fixture, "remove_from_queue", json!({ "track_id": 4 }), cx);
    assert_eq!(read_result(&removal_reply), json!({ "status": "removed" }));
    let missing_reply = call(&fixture, "remove_from_queue", json!({ "track_id": 4 }), cx);
    assert_eq!(read_failure(&missing_reply), "Track 4 is not in the queue");
    let shuffle_reply = call(&fixture, "toggle_shuffle", json!({}), cx);
    assert_eq!(
        read_result(&shuffle_reply),
        json!({ "status": "ok", "shuffle": true })
    );
    call(&fixture, "clear_queue", json!({}), cx);
    assert_eq!(list_queue(&fixture, cx), (Some(2), vec![], vec![]));
    fixture
        .player
        .update(cx, |player, cx| player.set_autoplay(false, cx));
    let last_skip_reply = call(&fixture, "skip_next", json!({}), cx);
    assert_eq!(read_failure(&last_skip_reply), "Nothing to skip to");
    assert_eq!(list_queue(&fixture, cx).0, Some(2));

    for (name, arguments) in [
        ("set_volume", json!({ "level": 1.5 })),
        ("set_repeat", json!({ "mode": "twice" })),
        ("seek_to", json!({ "position_seconds": -1 })),
        ("pause", json!({ "now": true })),
    ] {
        let reply = call(&fixture, name, arguments, cx);
        assert_eq!(read_error_code(&reply), -32602, "{name}");
    }
}

#[gpui_kit::test]
fn seeking_moves_the_position(cx: &mut TestAppContext) {
    let (fixture, _server, cx) = connect(cx);
    play(&fixture, &[1], cx);

    let reply = call(&fixture, "seek_to", json!({ "position_seconds": 90 }), cx);
    assert_eq!(read_result(&reply), json!({ "status": "seeking" }));
    let read_position = |cx: &mut VisualTestContext| {
        fixture
            .player
            .read_with(cx, |player, _| player.position_secs())
    };
    assert_eq!(read_position(cx), 90.);

    call(
        &fixture,
        "seek_to",
        json!({ "position_seconds": 99999 }),
        cx,
    );
    assert_eq!(read_position(cx), 200.);
}
