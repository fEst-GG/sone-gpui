use gpui_kit::{AppContext, RenderImage, TestAppContext, VisualTestContext};
use sone_audio::video::{VideoFrame, VideoSink};

use super::{
    draw, find_video_player, is_stop, list_calls, open_video, open_view, push_frame, read_status,
    serve_clear_video,
};
use crate::collection::test_support::wait_until;
use crate::video::frames::to_render_image;
use crate::video::surface::VideoSurface;
use crate::video::VideoStatus;

fn is_in_atlas(image: &RenderImage, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.has_image_atlas_entry(image))
}

#[gpui_kit::test]
fn frames_reach_the_atlas_and_leave_it_once_replaced_or_closed(cx: &mut TestAppContext) {
    let (server, _, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);

    let first_frame = push_frame(cx, 10);
    draw(cx);
    assert!(is_in_atlas(&first_frame, cx));
    let second_frame = push_frame(cx, 200);
    draw(cx);
    assert!(!is_in_atlas(&first_frame, cx));
    assert!(is_in_atlas(&second_frame, cx));

    let slot = find_video_player(cx).read_with(cx, |video_player, _| video_player.frame_slot());
    slot.unwrap().on_end_of_stream();
    wait_until(cx, |cx| read_status(cx) == Some(VideoStatus::Ended));
    find_video_player(cx).update(cx, |video_player, cx| video_player.close(cx));
    draw(cx);

    assert!(!is_in_atlas(&second_frame, cx));
    assert!(list_calls(cx).last().is_some_and(is_stop));
    assert!(cx.debug_bounds("video-player").is_none());
}

#[gpui_kit::test]
fn frames_shown_while_nothing_paints_do_not_pile_up(cx: &mut TestAppContext) {
    let surface = cx.new(|_| VideoSurface::default());

    for shade in 0..5 {
        let image = to_render_image(VideoFrame {
            width: 1,
            height: 1,
            bgra: vec![shade; 4],
        })
        .unwrap();
        surface.update(cx, |surface, cx| surface.show(image, cx));
    }

    assert_eq!(surface.read_with(cx, |surface, _| surface.stale_count()), 1);
}

#[gpui_kit::test]
fn the_close_button_takes_the_frames_out_of_the_atlas(cx: &mut TestAppContext) {
    let (server, _, cx) = open_view(cx);
    serve_clear_video(&server);
    open_video(cx, VideoStatus::Playing);
    let first_frame = push_frame(cx, 10);
    draw(cx);
    let second_frame = push_frame(cx, 20);
    draw(cx);
    assert!(is_in_atlas(&second_frame, cx));

    let close_bounds = cx.debug_bounds("video-close").unwrap();
    cx.simulate_click(close_bounds.center(), gpui_kit::Modifiers::default());
    draw(cx);

    assert_eq!(read_status(cx), None);
    assert!(!is_in_atlas(&first_frame, cx));
    assert!(!is_in_atlas(&second_frame, cx));
}
