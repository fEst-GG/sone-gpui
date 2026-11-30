use std::rc::Rc;

use fake_tidal::Fault;
use gpui_kit::base::slider::SliderEvent;
use gpui_kit::{AppContext, TestAppContext};
use serde_json::json;
use sone_audio::video::VideoSink;
use tidal_client::tidal_api::FavoriteKind;

use super::{
    find_video_player, is_stop, list_calls, make_track, open_video, open_view, read_status,
    serve_clear_video, VIDEO_ID,
};
use crate::collection::test_support::wait_until;
use crate::collection::Library;
use crate::idle_inhibition::IdleInhibition;
use crate::main_window::MainWindow;
use crate::playback::tests::make_source;
use crate::playback::{PlayEvent, PlayStart};
use crate::shortcuts::{dismiss_topmost, run, ActionId};
use crate::video::{VideoPlayer, VideoStatus, VideoView};
use crate::window_chrome::TitleBarMode;

#[gpui_kit::test]
fn escape_and_play_pause_act_on_an_open_video(cx: &mut TestAppContext) {
    let (server, player, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    let video_player = find_video_player(cx);
    video_player.update(cx, |video_player, cx| video_player.set_maximized(true, cx));

    cx.update(dismiss_topmost);
    assert!(video_player.read_with(cx, |video_player, _| !video_player.is_maximized()));
    cx.update(|window, cx| run(ActionId::PlayPause, &player, window, cx));
    assert_eq!(read_status(cx), Some(VideoStatus::Paused));
    assert!(player.read_with(cx, |player, _| player.is_stopped()));
    cx.update(dismiss_topmost);

    assert_eq!(read_status(cx), None);
}

#[gpui_kit::test]
fn a_promo_card_opens_the_video_it_names(cx: &mut TestAppContext) {
    let (server, _, cx) = open_view(cx);
    let video = json!({ "id": VIDEO_ID, "title": "Promo clip", "duration": 210 });
    server.fail_next(
        "GET",
        &format!("/videos/{VIDEO_ID}?"),
        Fault::Status(200, video.to_string()),
    );
    serve_clear_video(&server);
    let promo = json!({ "type": "MAGAZINE", "data": {
        "type": "VIDEO", "artifactId": VIDEO_ID.to_string(), "header": "Promo",
    }});

    cx.update(|_, cx| VideoPlayer::open_item(&promo, cx));
    wait_until(cx, |cx| read_status(cx) == Some(VideoStatus::Playing));

    let video_details = find_video_player(cx).read_with(cx, |video_player, _| {
        video_player
            .session()
            .map(|session| (session.video().title.clone(), session.duration_secs()))
    });
    assert_eq!(video_details, Some(("Promo clip".into(), 210.)));
}

#[gpui_kit::test]
fn a_like_and_a_stop_of_the_stopped_track_leave_the_open_video_alone(cx: &mut TestAppContext) {
    let (server, player, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    let stop_count = list_calls(cx).iter().filter(|call| is_stop(call)).count();

    cx.update(|window, cx| run(ActionId::ToggleLike, &player, window, cx));
    player.update(cx, |player, cx| player.stop(cx));
    cx.run_until_parked();

    let is_liked = cx.update(|_, cx| {
        Library::global(cx)
            .read(cx)
            .is_favorite(FavoriteKind::Video, &VIDEO_ID.to_string())
    });
    assert!(is_liked);
    assert_eq!(
        list_calls(cx).iter().filter(|call| is_stop(call)).count(),
        stop_count
    );
    assert_eq!(read_status(cx), Some(VideoStatus::Playing));
}

#[gpui_kit::test]
fn only_a_track_the_user_asks_for_cancels_a_promo_lookup(cx: &mut TestAppContext) {
    let (server, player, cx) = open_view(cx);
    let _held_video = server.hold_next("GET", &format!("/videos/{VIDEO_ID}?"));
    let promo = json!({ "type": "VIDEO", "artifactId": VIDEO_ID.to_string() });
    cx.update(|_, cx| VideoPlayer::open_item(&promo, cx));
    let video_player = find_video_player(cx);
    let has_lookup = |cx: &mut gpui_kit::VisualTestContext| {
        video_player.read_with(cx, |video_player, _| video_player.lookup_task.is_some())
    };

    player.update(cx, |_, cx| {
        cx.emit(PlayEvent::Started(Rc::new(PlayStart {
            track: make_track(1, "track"),
            source: None,
            is_local: false,
            stream_info: None,
            is_chosen_by_user: true,
        })))
    });
    assert!(has_lookup(cx));
    player.update(cx, |player, cx| {
        player.play_queue(vec![make_track(2, "track")], 0, make_source(), cx)
    });

    assert!(!has_lookup(cx));
}

#[gpui_kit::test]
fn closing_the_window_to_the_tray_pauses_the_video(cx: &mut TestAppContext) {
    let (server, player, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    assert!(cx.update(|_, cx| IdleInhibition::is_screen_held(cx)));

    cx.update(|_, cx| MainWindow::init(player.clone(), TitleBarMode::Native, true, cx));
    cx.update(MainWindow::prepare_close);

    assert_eq!(read_status(cx), Some(VideoStatus::Paused));
    let is_held =
        cx.update(|_, cx| IdleInhibition::is_screen_held(cx) || IdleInhibition::is_sleep_held(cx));
    assert!(!is_held);
}

#[gpui_kit::test]
fn a_drag_cut_short_by_the_end_of_the_video_lets_go(cx: &mut TestAppContext) {
    let (server, player, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    let view = cx.update(|window, cx| cx.new(|cx| VideoView::new(player.clone(), window, cx)));
    let slider = view.read_with(cx, |view, _| view.seek_slider().clone());
    slider.update(cx, |_, cx| cx.emit(SliderEvent::Change(0.5.into())));
    assert_eq!(view.read_with(cx, |view, _| view.drag_ratio()), Some(0.5));

    let slot = find_video_player(cx).read_with(cx, |video_player, _| video_player.frame_slot());
    slot.unwrap().on_end_of_stream();
    wait_until(cx, |cx| read_status(cx) == Some(VideoStatus::Ended));
    slider.update(cx, |_, cx| cx.emit(SliderEvent::Release(0.5.into())));

    assert_eq!(view.read_with(cx, |view, _| view.drag_ratio()), None);
}
