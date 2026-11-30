mod controls;
mod frames;
mod fullscreen;
mod idle;

use std::sync::Arc;

use base64::Engine;
use fake_tidal::{FakeTidal, Fault};
use gpui_kit::base::Root;
use gpui_kit::{AppContext, Entity, RenderImage, TestAppContext, VisualTestContext};
use serde_json::{json, Value};
use sone_audio::video::{VideoFrame, VideoSink};
use tidal_client::tidal_api::TidalTrack;

use super::stream::{PROTECTED_MESSAGE, PROXY_MESSAGE};
use super::{VideoPlayer, VideoStatus, VideoView};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until};
use crate::playback::tests::make_source;
use crate::playback::{AudioCall, PipelineFailed, PipelineFinished, Player};

const VIDEO_ID: u64 = 75;
const HLS_URL: &str = "https://video.example/master.m3u8";

fn make_track(id: u64, item_type: &str) -> TidalTrack {
    serde_json::from_value(json!({
        "id": id, "title": "Clip", "duration": 200, "itemType": item_type,
    }))
    .unwrap()
}

fn serve_video(server: &FakeTidal, manifest: Value) {
    let body = json!({
        "videoId": VIDEO_ID,
        "videoQuality": "HIGH",
        "manifestMimeType": "application/vnd.tidal.emu",
        "manifest": base64::engine::general_purpose::STANDARD.encode(manifest.to_string()),
    });
    server.fail_next(
        "GET",
        "playbackinfopostpaywall",
        Fault::Status(200, body.to_string()),
    );
}

pub(crate) fn serve_clear_video(server: &FakeTidal) {
    serve_video(
        server,
        json!({ "urls": [HLS_URL], "encryptionType": "NONE" }),
    );
}

fn open_view(cx: &mut TestAppContext) -> (FakeTidal, Entity<Player>, &mut VisualTestContext) {
    let (server, player, _, cx) = open_view_entity(cx);
    (server, player, cx)
}

fn open_view_entity(
    cx: &mut TestAppContext,
) -> (
    FakeTidal,
    Entity<Player>,
    Entity<VideoView>,
    &mut VisualTestContext,
) {
    let server = connect_library(cx, |_| {});
    let player = cx.update(|cx| VideoPlayer::global(cx).read(cx).player.clone());
    let view_player = player.clone();
    let view = std::cell::OnceCell::new();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let video_view = cx.new(|cx| VideoView::new(view_player, window, cx));
        view.set(video_view.clone()).ok();
        Root::new(video_view, window, cx)
    });
    (server, player, view.into_inner().unwrap(), cx)
}

pub(crate) fn find_video_player(cx: &mut VisualTestContext) -> Entity<VideoPlayer> {
    cx.update(|_, cx| VideoPlayer::global(cx))
}

fn read_status(cx: &mut VisualTestContext) -> Option<VideoStatus> {
    find_video_player(cx).read_with(cx, |video_player, _| {
        video_player.session().map(|session| session.status())
    })
}

pub(crate) fn open_video(cx: &mut VisualTestContext, status: VideoStatus) {
    cx.update(|_, cx| VideoPlayer::open_global(make_track(VIDEO_ID, "video"), cx));
    wait_until(cx, |cx| read_status(cx) == Some(status));
}

fn list_calls(cx: &mut VisualTestContext) -> Vec<AudioCall> {
    cx.update(|_, cx| AppState::global(cx).audio_commands.calls())
}

fn count_calls(cx: &mut VisualTestContext, is_counted: fn(&AudioCall) -> bool) -> usize {
    list_calls(cx)
        .iter()
        .filter(|call| is_counted(call))
        .count()
}

fn is_video_play(call: &AudioCall) -> bool {
    matches!(call, AudioCall::PlayVideo { .. })
}

fn is_stop(call: &AudioCall) -> bool {
    *call == AudioCall::Stop
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

fn read_frame(cx: &mut VisualTestContext) -> Option<Arc<RenderImage>> {
    cx.update(|_, cx| {
        let surface = VideoPlayer::global(cx).read(cx).surface().clone();
        let image = surface.read(cx).frame().cloned();
        image
    })
}

fn push_frame(cx: &mut VisualTestContext, shade: u8) -> Arc<RenderImage> {
    let slot = find_video_player(cx).read_with(cx, |video_player, _| video_player.frame_slot());
    let previous_id = read_frame(cx).map(|image| image.id);
    slot.unwrap().on_frame(VideoFrame {
        width: 2,
        height: 2,
        bgra: vec![shade; 16],
    });
    wait_until(cx, |cx| read_frame(cx).map(|image| image.id) != previous_id);
    read_frame(cx).unwrap()
}

#[gpui_kit::test]
fn a_clear_video_plays_while_the_track_waits_at_its_place(cx: &mut TestAppContext) {
    let (server, player, cx) = open_view(cx);
    serve_clear_video(&server);
    player.update(cx, |player, cx| {
        let tracks = vec![make_track(1, "track"), make_track(2, "track")];
        player.play_queue(tracks, 0, make_source(), cx);
        player.force_position(42., true, cx);
    });

    open_video(cx, VideoStatus::Playing);

    let calls = list_calls(cx);
    let stop_index = calls.iter().rposition(is_stop);
    let play_index = calls.iter().position(|call| {
        *call
            == AudioCall::PlayVideo {
                uri: HLS_URL.into(),
            }
    });
    assert!(stop_index.is_some() && stop_index < play_index, "{calls:?}");
    player.read_with(cx, |player, _| {
        assert!(player.is_stopped() && !player.is_playing());
        assert_eq!(player.current_track().map(|track| track.id), Some(1));
        assert_eq!(player.queue_len(), 2);
    });
    let stop_count = count_calls(cx, is_stop);

    player.update(cx, |player, cx| player.toggle_play(cx));
    cx.run_until_parked();

    assert!(!find_video_player(cx).read_with(cx, |video_player, _| video_player.is_open()));
    assert_eq!(count_calls(cx, is_stop), stop_count + 1);
    assert_eq!(
        player.read_with(cx, |player, _| player.position_secs()),
        42.
    );
}

#[gpui_kit::test]
fn a_protected_video_is_refused_with_a_message(cx: &mut TestAppContext) {
    let (server, _, cx) = open_view(cx);
    serve_video(&server, json!({ "urls": [HLS_URL], "keyId": "a1b2" }));

    open_video(cx, VideoStatus::Failed);
    draw(cx);

    let message = find_video_player(cx).read_with(cx, |video_player, _| {
        video_player
            .session()
            .and_then(|session| session.message().cloned())
    });
    assert_eq!(message.as_deref(), Some(PROTECTED_MESSAGE));
    assert!(cx.debug_bounds("video-status").is_some());
    assert_eq!(count_calls(cx, is_video_play), 0);
}

#[gpui_kit::test]
fn a_new_video_stops_the_one_before_it(cx: &mut TestAppContext) {
    let (server, _, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    let stop_count = count_calls(cx, is_stop);
    serve_video(&server, json!({ "urls": [HLS_URL], "keyId": "a1b2" }));

    open_video(cx, VideoStatus::Failed);

    assert_eq!(count_calls(cx, is_stop), stop_count + 1);
}

#[gpui_kit::test]
fn engine_events_end_or_fail_only_a_running_video(cx: &mut TestAppContext) {
    let (server, player, cx) = open_view(cx);
    let _held_stream = server.hold_next("GET", "playbackinfopostpaywall");
    cx.update(|_, cx| VideoPlayer::open_global(make_track(VIDEO_ID, "video"), cx));
    wait_until(cx, |_| server.held_count() == 0);
    let report_failure = |cx: &mut VisualTestContext| {
        player.update(cx, |_, cx| {
            cx.emit(PipelineFailed {
                payload: "{}".into(),
            })
        });
        cx.run_until_parked();
    };
    report_failure(cx);
    assert_eq!(read_status(cx), Some(VideoStatus::Loading));
    drop(_held_stream);
    find_video_player(cx).update(cx, |video_player, cx| video_player.close(cx));

    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    player.update(cx, |_, cx| cx.emit(PipelineFinished));
    cx.run_until_parked();
    assert_eq!(read_status(cx), Some(VideoStatus::Ended));
    serve_clear_video(&server);
    find_video_player(cx).update(cx, |video_player, cx| video_player.toggle_play(cx));
    wait_until(cx, |cx| read_status(cx) == Some(VideoStatus::Playing));
    assert_eq!(count_calls(cx, is_video_play), 2);

    report_failure(cx);

    assert_eq!(read_status(cx), Some(VideoStatus::Failed));
}

#[gpui_kit::test]
fn a_proxy_turned_on_mid_video_says_so(cx: &mut TestAppContext) {
    let (server, player, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    let payload = json!({
        "kind": "playback_error",
        "message": "proxy blocked: the video demuxer fetches its segments past the proxy",
    });

    player.update(cx, |_, cx| {
        cx.emit(PipelineFailed {
            payload: payload.to_string(),
        })
    });
    cx.run_until_parked();

    let message = find_video_player(cx).read_with(cx, |video_player, _| {
        video_player
            .session()
            .and_then(|session| session.message().cloned())
    });
    assert_eq!(message.as_deref(), Some(PROXY_MESSAGE));
}
