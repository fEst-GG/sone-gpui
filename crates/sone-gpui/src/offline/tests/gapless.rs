use fake_tidal::{FakeTidal, Fault};
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use sone_net::ProxySettings;
use sone_store::OfflineCollection;
use tidal_client::tidal_api::TidalTrack;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use super::failures::{confirm_start, open_streaming_player, play};
use super::{enable, love, make_player, open_favorites, wait_until_ready};
use crate::backend::AppState;
use crate::collection::test_support::{
    connect_library, fail_next_stream, serve_next_legacy_stream, wait_until,
    PLAYBACK_MANIFEST_QUERY,
};
use crate::playback::{AudioCall, AudioEvent, GaplessSettings, PlaybackSource, Player};
use crate::settings::AppSettings;

pub(super) fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    ids.iter()
        .map(|id| {
            serde_json::from_value(
                serde_json::json!({ "id": id, "title": "Song", "duration": 180 }),
            )
            .unwrap()
        })
        .collect()
}

pub(super) fn calls(cx: &mut VisualTestContext) -> Vec<AudioCall> {
    cx.update(|_, cx| AppState::global(cx).audio_commands.calls())
}

fn has_armed(cx: &mut VisualTestContext, id: u64) -> bool {
    calls(cx)
        .iter()
        .any(|call| matches!(call, AudioCall::SetNext { track_id, .. } if *track_id == id))
}

pub(super) fn start<'a>(
    server: &FakeTidal,
    ids: &[u64],
    cx: &'a mut TestAppContext,
) -> (
    Entity<Player>,
    UnboundedSender<AudioEvent>,
    &'a mut VisualTestContext,
) {
    let (sender, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    love(cx, server, ids);
    enable(cx, OfflineCollection::LovedTracks);
    wait_until_ready(cx, ids);
    let source = PlaybackSource {
        kind: "favorites".into(),
        id: "favorites".into(),
        name: "Loved Tracks".into(),
    };
    player.update(cx, |player, cx| {
        player.play_queue(make_tracks(ids), 0, source, cx)
    });
    wait_until(cx, |cx| {
        player.read_with(cx, |player, _| player.is_stream_resolved())
    });
    let generation = player.read_with(cx, |player, _| player.play_generation());
    let result = Ok(());
    sender
        .send(AudioEvent::PlayStarted { generation, result })
        .unwrap();
    cx.run_until_parked();
    (player, sender, cx)
}

pub(super) fn current_id(player: &Entity<Player>, cx: &mut VisualTestContext) -> Option<u64> {
    player.read_with(cx, |player, _| player.current_track().map(|t| t.id))
}

#[gpui_kit::test]
fn the_next_downloaded_track_is_armed_and_adopted_when_the_pipeline_advances(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = start(&server, &[1, 2, 3], cx);
    wait_until(cx, |cx| has_armed(cx, 2));
    assert!(calls(cx).contains(&AudioCall::SetNext {
        track_id: 2,
        qid: player.read_with(cx, |p, _| p.model().context()[0].qid.to_string()),
        uri: "appsrc://2".into(),
        norm_gain: 1.,
    }));

    let qid = player.read_with(cx, |player, _| player.model().context()[0].qid);
    let payload = format!(r#"{{"trackId":2,"qid":"{qid}"}}"#);
    events
        .send(AudioEvent::Pipeline {
            name: "track-advanced".into(),
            payload,
        })
        .unwrap();

    wait_until(cx, |cx| has_armed(cx, 3));
    assert_eq!(current_id(&player, cx), Some(2));
    player.read_with(cx, |player, _| {
        assert_eq!(player.model().history().len(), 1);
        assert_eq!(player.model().context().len(), 1);
        assert!(player.stream_info().is_some());
    });
}

#[gpui_kit::test]
fn a_queue_change_re_arms_or_clears_the_next_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, _events, cx) = start(&server, &[1, 2, 3], cx);
    wait_until(cx, |cx| has_armed(cx, 2));

    player.update(cx, |player, cx| player.insert_next(make_tracks(&[3]), cx));
    wait_until(cx, |cx| has_armed(cx, 3));

    player.update(cx, |player, cx| player.remove_from_queue(0, cx));
    player.update(cx, |player, cx| player.clear_queue(cx));
    wait_until(cx, |cx| calls(cx).contains(&AudioCall::ClearNext));
    assert_eq!(player.read_with(cx, |p, _| p.armed_track_id()), None);
}

#[gpui_kit::test]
fn repeat_one_and_a_stopped_player_arm_nothing(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, _events, cx) = start(&server, &[1, 2], cx);
    wait_until(cx, |cx| has_armed(cx, 2));

    player.update(cx, |player, cx| {
        player.cycle_repeat(cx);
        player.cycle_repeat(cx);
    });

    wait_until(cx, |cx| calls(cx).contains(&AudioCall::ClearNext));
    assert_eq!(player.read_with(cx, |p, _| p.armed_track_id()), None);
}

#[gpui_kit::test]
fn a_track_still_starting_does_not_start_after_the_player_stops(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (_sender, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let page_player = make_player(cx);
    let (_, cx) = open_favorites(cx, page_player);
    let held_reply = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);
    player.update(cx, |player, cx| {
        let source = PlaybackSource {
            kind: "playlist".into(),
            id: "p".into(),
            name: "P".into(),
        };
        player.play_queue(make_tracks(&[1]), 0, source, cx)
    });
    wait_until(cx, |_| {
        !server
            .requests_to("GET", PLAYBACK_MANIFEST_QUERY)
            .is_empty()
    });

    let started_generation = player.read_with(cx, |player, _| player.play_generation());
    player.update(cx, |player, cx| player.stop(cx));
    held_reply.release();
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_ne!(player.play_generation(), started_generation);
        assert!(!player.is_start_pending());
        assert!(!player.is_stream_resolved());
    });
    assert!(!calls(cx)
        .iter()
        .any(|call| matches!(call, AudioCall::Play { .. })));
}

#[gpui_kit::test]
fn events_already_queued_when_the_player_stops_are_ignored(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = start(&server, &[1, 2, 3], cx);
    wait_until(cx, |cx| has_armed(cx, 2));
    let qid = player.read_with(cx, |player, _| player.model().context()[0].qid);

    player.update(cx, |player, cx| player.stop(cx));
    let advanced = format!(r#"{{"trackId":2,"qid":"{qid}"}}"#);
    for (name, payload) in [("track-finished", "null"), ("track-advanced", &advanced)] {
        let (name, payload) = (name.into(), payload.to_string());
        events.send(AudioEvent::Pipeline { name, payload }).unwrap();
    }
    cx.run_until_parked();

    assert_eq!(current_id(&player, cx), Some(1));
    assert!(player.read_with(cx, |player, _| !player.is_playing()));
    let plays = calls(cx)
        .iter()
        .filter(|call| matches!(call, AudioCall::Play { .. }))
        .count();
    assert_eq!(plays, 1);
}

#[gpui_kit::test]
fn a_next_track_that_cannot_be_resolved_leaves_nothing_armed(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, _events, cx) = start(&server, &[1, 2], cx);
    wait_until(cx, |cx| has_armed(cx, 2));
    assert!(!calls(cx).contains(&AudioCall::ClearNext));
    fail_next_stream(&server, Fault::Status(404, "{}".into()));

    player.update(cx, |player, cx| player.insert_next(make_tracks(&[9]), cx));

    wait_until(cx, |cx| calls(cx).contains(&AudioCall::ClearNext));
    assert_eq!(player.read_with(cx, |p, _| p.armed_track_id()), None);
}

fn set_next_count(cx: &mut VisualTestContext, id: u64) -> usize {
    calls(cx)
        .iter()
        .filter(|call| matches!(call, AudioCall::SetNext { track_id, .. } if *track_id == id))
        .count()
}

#[gpui_kit::test]
fn exclusive_mode_bit_perfect_and_the_setting_decide_whether_a_track_is_armed(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    let (player, _events, cx) = start(&server, &[1, 2], cx);
    wait_until(cx, |cx| has_armed(cx, 2));
    let apply = |is_gapless, is_exclusive, is_bit_perfect, cx: &mut VisualTestContext| {
        let settings = GaplessSettings {
            is_gapless,
            is_exclusive,
            is_bit_perfect,
        };
        player.update(cx, |player, cx| player.apply_gapless_settings(settings, cx));
    };

    apply(true, true, false, cx);
    wait_until(cx, |cx| calls(cx).contains(&AudioCall::ClearNext));
    assert_eq!(player.read_with(cx, |p, _| p.armed_track_id()), None);

    apply(true, false, false, cx);
    wait_until(cx, |cx| set_next_count(cx, 2) == 2);

    apply(true, false, true, cx);
    wait_until(cx, |cx| {
        player.read_with(cx, |p, _| p.armed_track_id()).is_none()
    });
    apply(false, false, false, cx);
    cx.run_until_parked();
    assert_eq!(player.read_with(cx, |p, _| p.armed_track_id()), None);
    assert_eq!(set_next_count(cx, 2), 2);
}

#[gpui_kit::test]
fn a_saved_proxy_arms_the_same_next_track_again(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, _events, cx) = start(&server, &[1, 2], cx);
    wait_until(cx, |cx| has_armed(cx, 2));
    cx.update(|_, cx| AppSettings::init(player.clone(), cx));
    let settings = cx.update(|_, cx| AppSettings::global(cx));
    settings.update(cx, |settings, _| {
        settings.use_test_proxy_probe("http://api.invalid/v1/ping")
    });

    settings.update(cx, |settings, cx| {
        settings.set_proxy(ProxySettings::default(), cx)
    });

    wait_until(cx, |cx| set_next_count(cx, 2) == 2);
}

#[gpui_kit::test]
fn a_proxy_change_arms_the_same_next_track_again(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, _events, cx) = start(&server, &[1, 2], cx);
    wait_until(cx, |cx| has_armed(cx, 2));

    player.update(cx, |player, cx| player.handle_proxy_change(true, cx));

    wait_until(cx, |cx| set_next_count(cx, 2) == 2);
}

#[gpui_kit::test]
fn a_proxy_without_dash_arms_the_next_track_from_the_legacy_endpoint(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
    wait_until(cx, |cx| has_armed(cx, 2));
    serve_next_legacy_stream(&server, "HIGH");

    player.update(cx, |player, cx| player.handle_proxy_change(false, cx));

    wait_until(cx, |cx| set_next_count(cx, 2) == 2);
    assert_eq!(server.requests_to("GET", "tracks/2/playbackinfo").len(), 1);
    assert_eq!(server.requests_to("GET", "trackManifests/2?").len(), 1);
}
