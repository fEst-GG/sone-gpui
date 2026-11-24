use fake_tidal::Fault;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use sone_store::{OfflineCollection, OfflinePlay};
use tidal_client::tidal_api::TidalTrack;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use super::{cut_connection, enable, love, make_player, open_favorites, sync, wait_until_ready};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until};
use crate::playback::{AudioEvent, PlaybackSource, Player};
use gpui_kit::AppContext;

fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    ids.iter()
        .map(|id| {
            serde_json::from_value(
                serde_json::json!({ "id": id, "title": "Song", "duration": 180 }),
            )
            .unwrap()
        })
        .collect()
}

fn make_connected_player(cx: &mut TestAppContext) -> (Entity<Player>, UnboundedSender<AudioEvent>) {
    let (sender, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), true, cx));
    (player, sender)
}

fn play(player: &Entity<Player>, ids: &[u64], cx: &mut VisualTestContext) {
    let source = PlaybackSource {
        id: "favorites".into(),
        name: "Loved Tracks".into(),
    };
    player.update(cx, |player, cx| {
        player.play_queue(make_tracks(ids), 0, source, cx)
    });
}

fn current_id(player: &Entity<Player>, cx: &mut VisualTestContext) -> Option<u64> {
    player.read_with(cx, |player, _| player.current_track().map(|track| track.id))
}

fn finish_start(
    player: &Entity<Player>,
    events: &UnboundedSender<AudioEvent>,
    result: Result<(), String>,
    cx: &mut VisualTestContext,
) {
    wait_until(cx, |cx| {
        player.read_with(cx, |player, _| player.is_stream_resolved())
    });
    let generation = player.read_with(cx, |player, _| player.play_generation());
    let event = AudioEvent::PlayStarted { generation, result };
    events.send(event).unwrap();
    cx.run_until_parked();
}

fn list_plays(cx: &mut VisualTestContext) -> Vec<OfflinePlay> {
    cx.update(|_, cx| {
        let store = AppState::global(cx).collection.store().clone();
        store.offline_plays().unwrap()
    })
}

#[gpui_kit::test]
fn a_downloaded_track_plays_from_its_file_and_is_recorded(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    love(cx, &server, &[1]);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, &[1]);
    server.clear_requests();

    play(&player, &[1, 2], cx);
    finish_start(&player, &events, Ok(()), cx);

    assert!(server.requests_to("GET", "playbackinfo").is_empty());
    player.read_with(cx, |player, _| {
        let info = player.stream_info().unwrap();
        assert_eq!(info.audio_quality.as_deref(), Some("HI_RES_LOSSLESS"));
        assert_eq!(info.codec.as_deref(), Some("FLAC"));
        assert_eq!(info.track_replay_gain, Some(-6.5));
    });
    assert!(list_plays(cx).is_empty());

    let event = AudioEvent::Pipeline {
        name: "track-finished".into(),
        payload: "null".into(),
    };
    events.send(event).unwrap();
    wait_until(cx, |cx| !list_plays(cx).is_empty());

    let plays = list_plays(cx);
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0].track_id, 1);
    assert_eq!(plays[0].source_id.as_deref(), Some("favorites"));
    assert_eq!(plays[0].quality.as_deref(), Some("HI_RES_LOSSLESS"));
    assert_eq!(plays[0].end_position_secs, 180.);
    assert_eq!(current_id(&player, cx), Some(2));
}

#[gpui_kit::test]
fn a_file_that_does_not_play_is_streamed_instead(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    love(cx, &server, &[1]);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, &[1]);
    server.clear_requests();
    play(&player, &[1], cx);

    finish_start(&player, &events, Err("the file is damaged".into()), cx);

    wait_until(cx, |_| {
        !server.requests_to("GET", "playbackinfo").is_empty()
    });
    assert!(list_plays(cx).is_empty());
}

#[gpui_kit::test]
fn a_track_played_from_the_network_is_not_downloaded(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, _events) = make_connected_player(cx);
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    for _ in 0..4 {
        let fault = Fault::Status(404, "{}".into());
        server.fail_next("GET", "playbackinfo", fault);
    }

    play(&player, &[1], cx);
    wait_until(cx, |_| {
        !server.requests_to("GET", "playbackinfo").is_empty()
    });
    sync(cx);

    assert!(server.requests_to("GET", "trackManifests").is_empty());
    assert!(server.requests_to("GET", "/media/").is_empty());
}

#[gpui_kit::test]
fn without_a_connection_the_queue_skips_to_the_next_downloaded_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    love(cx, &server, &[1, 3]);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, &[1, 3]);
    cut_connection(cx);
    play(&player, &[1, 2, 3], cx);
    finish_start(&player, &events, Ok(()), cx);

    player.update(cx, |player, cx| player.play_next(cx));

    assert_eq!(current_id(&player, cx), Some(3));
}
