use gpui_kit::{AppContext, Entity, TestAppContext};
use tidal_client::stream_selection::compute_norm_gain;
use tidal_client::tidal_api::StreamInfo;

use super::audio_engine::AudioCall;
use super::gapless::ArmedTrack;
use super::Player;
use crate::backend::AppState;
use crate::collection::test_support::open_library;

fn open_player(cx: &mut TestAppContext) -> Entity<Player> {
    open_library(cx, |_| {});
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx))
}

fn make_stream_info(track_gain: f64, album_gain: f64) -> StreamInfo {
    serde_json::from_value(serde_json::json!({
        "url": "https://cdn.example/track.flac",
        "trackReplayGain": track_gain,
        "trackPeakAmplitude": 0.5,
        "albumReplayGain": album_gain,
        "albumPeakAmplitude": 0.9,
    }))
    .unwrap()
}

fn calls(cx: &mut TestAppContext) -> Vec<AudioCall> {
    cx.update(|cx| AppState::global(cx).audio_commands.calls())
}

#[gpui_kit::test]
fn the_playing_track_gets_its_normalization_gain_the_moment_the_switch_flips(
    cx: &mut TestAppContext,
) {
    let player = open_player(cx);
    player.update(cx, |player, _| {
        player.stream_info = Some(make_stream_info(-6., -3.));
    });

    player.update(cx, |player, cx| player.set_normalization(true, cx));
    player.update(cx, |player, cx| player.set_normalization(false, cx));

    let expected = compute_norm_gain(Some(-6.), Some(0.5));
    assert_ne!(expected, 1.);
    assert_eq!(
        calls(cx),
        [
            AudioCall::SetNormalizationGain { gain: expected },
            AudioCall::SetNormalizationGain { gain: 1. },
        ]
    );
}

#[gpui_kit::test]
fn the_armed_next_track_is_armed_again_with_the_new_gain(cx: &mut TestAppContext) {
    let player = open_player(cx);
    player.update(cx, |player, _| {
        player.gapless.armed_track = Some(ArmedTrack {
            track_id: 7,
            qid: 3,
            uri: "appsrc://7".into(),
            stream_info: make_stream_info(-6., -3.),
            is_local: false,
        });
    });

    player.update(cx, |player, cx| player.set_normalization(true, cx));

    let expected = compute_norm_gain(Some(-6.), Some(0.5));
    assert_eq!(
        calls(cx),
        [AudioCall::SetNext {
            track_id: 7,
            qid: "3".into(),
            uri: "appsrc://7".into(),
            norm_gain: expected,
        }]
    );
}

#[gpui_kit::test]
fn nothing_is_sent_when_no_track_is_loaded(cx: &mut TestAppContext) {
    let player = open_player(cx);

    player.update(cx, |player, cx| player.set_normalization(true, cx));

    assert!(calls(cx).is_empty());
    assert!(player.read_with(cx, |player, _| player.is_normalization_enabled()));
}
