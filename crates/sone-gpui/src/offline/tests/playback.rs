use fake_tidal::{FakeTidal, Fault};
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use sone_net::proxy::HostCaps;
use sone_net::ProxySettings;
use sone_store::{OfflineCollection, OfflinePlay};
use tidal_client::tidal_api::TidalTrack;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use super::{
    cut_connection, enable, is_shown, love, make_player, open_favorites, sync, wait_until_ready,
    Downloads,
};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until};
use crate::playback::{AudioEvent, PlaybackSource, Player};
use crate::reports::test_support::{disable_gapless, RecordingSink};
use crate::reports::PlayReports;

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
        kind: "favorites".into(),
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

    assert!(server
        .requests_to("GET", "tracks/1/playbackinfo")
        .is_empty());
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

fn start_with_file<'a>(
    server: &FakeTidal,
    player: &Entity<Player>,
    cx: &'a mut TestAppContext,
) -> &'a mut VisualTestContext {
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    love(cx, server, &[1]);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, &[1]);
    server.clear_requests();
    play(player, &[1], cx);
    cx
}

fn fail_playback(kind: &str, events: &UnboundedSender<AudioEvent>, cx: &mut VisualTestContext) {
    let event = AudioEvent::Pipeline {
        name: "audio-error".into(),
        payload: format!(r#"{{"kind":"{kind}"}}"#),
    };
    events.send(event).unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_file_that_fails_while_paused_stays_paused(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    let cx = start_with_file(&server, &player, cx);
    finish_start(&player, &events, Ok(()), cx);
    player.update(cx, |player, cx| player.toggle_play(cx));

    fail_playback("playback_error", &events, cx);

    wait_until(cx, |_| {
        !server.requests_to("GET", "playbackinfo").is_empty()
    });
    assert!(!player.read_with(cx, |player, _| player.is_playing()));
}

#[gpui_kit::test]
fn a_device_error_neither_streams_nor_bars_the_file(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    let cx = start_with_file(&server, &player, cx);
    finish_start(&player, &events, Ok(()), cx);

    fail_playback("device_busy", &events, cx);
    fail_playback("playback_error", &events, cx);
    player.update(cx, |player, cx| player.toggle_play(cx));
    finish_start(&player, &events, Ok(()), cx);

    assert!(server.requests_to("GET", "playbackinfo").is_empty());
    assert_eq!(list_plays(cx).len(), 1);
}

#[gpui_kit::test]
fn the_play_in_progress_is_recorded_when_the_app_quits(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    let window_cx = start_with_file(&server, &player, cx);
    finish_start(&player, &events, Ok(()), window_cx);
    let store = window_cx.update(|_, cx| AppState::global(cx).collection.store().clone());

    cx.quit();

    assert_eq!(store.offline_plays().unwrap().len(), 1);
}

#[gpui_kit::test]
fn a_queue_filled_without_a_connection_starts_at_a_downloaded_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, _events) = make_connected_player(cx);
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    love(cx, &server, &[3]);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, &[3]);
    cut_connection(cx);

    player.update(cx, |player, cx| {
        player.add_to_queue(make_tracks(&[2, 3]), cx)
    });

    assert_eq!(current_id(&player, cx), Some(3));
}

#[gpui_kit::test]
fn a_stream_that_opens_proves_the_connection(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, _events) = make_connected_player(cx);
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    cut_connection(cx);
    cx.update(|_, cx| {
        let caps = HostCaps::assume_all_present();
        let http = &AppState::global(cx).http;
        http.apply(&ProxySettings::default(), &caps).unwrap();
    });
    use base64::Engine;
    let manifest =
        base64::engine::general_purpose::STANDARD.encode(r#"{"urls":["http://localhost/a"]}"#);
    let body =
        format!(r#"{{"manifestMimeType":"application/vnd.tidal.bts","manifest":"{manifest}"}}"#);
    server.fail_next("GET", "playbackinfo", Fault::Status(200, body));

    play(&player, &[1], cx);

    wait_until(cx, |cx| !is_shown(cx, "offline-notice"));
}

#[gpui_kit::test]
fn files_play_again_once_a_sync_reached_the_account(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    love(cx, &server, &[1]);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, &[1]);
    cx.update(|_, cx| {
        let store = AppState::global(cx).collection.store().clone();
        store.record_verified_session(1, 1000).unwrap();
    });
    let is_expired =
        |cx: &mut VisualTestContext| cx.update(|_, cx| Downloads::global(cx).read(cx).is_expired());
    cx.update(|_, cx| {
        let album = OfflineCollection::Album(99);
        let edit = Downloads::global(cx)
            .update(cx, |downloads, cx| downloads.set_enabled(album, false, cx));
        edit.detach();
    });
    wait_until(cx, is_expired);

    sync(cx);

    wait_until(cx, |cx| !is_expired(cx));
}

#[gpui_kit::test]
fn a_file_that_does_not_play_continues_the_same_play_from_the_network(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events) = make_connected_player(cx);
    disable_gapless(&player, cx);
    let sink = RecordingSink::default();
    let (_notices, receiver) = unbounded_channel();
    let _reports = cx
        .update(|cx| PlayReports::with_sink(Box::new(sink.clone()), receiver, player.clone(), cx));
    let cx = start_with_file(&server, &player, cx);
    finish_start(&player, &events, Ok(()), cx);
    assert_eq!(sink.take(), ["started 1 chosen"]);

    crate::collection::test_support::serve_next_stream(&server);
    fail_playback("playback_error", &events, cx);
    player.update(cx, |player, cx| player.pause(cx));
    finish_start(&player, &events, Ok(()), cx);

    assert_eq!(sink.take(), ["paused 0"]);
}
