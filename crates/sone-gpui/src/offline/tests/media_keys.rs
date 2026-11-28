use std::cell::RefCell;
use std::rc::Rc;

use fake_tidal::FakeTidal;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use sone_services::mpris::{MprisCommand, MprisRequest};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use super::failures::{
    confirm_start, disable_gapless, open_streaming_player, play, playback_requests,
};
use super::gapless::current_id;
use crate::collection::test_support::{connect_library, wait_until};
use crate::media_session::{MediaSession, MprisSink};
use crate::playback::{Player, Repeat, Seeked};

struct DiscardSink;

impl MprisSink for DiscardSink {
    fn send(&self, _: MprisCommand) {}
}

fn send(
    requests: &UnboundedSender<MprisRequest>,
    request: MprisRequest,
    cx: &mut VisualTestContext,
) {
    requests.send(request).unwrap();
    cx.run_until_parked();
}

fn is_playing(player: &Entity<Player>, cx: &mut VisualTestContext) -> bool {
    player.read_with(cx, |player, _| player.is_playing())
}

#[gpui_kit::test]
fn media_key_requests_drive_the_player(cx: &mut TestAppContext) {
    let _server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    play(&player, &[1, 2, 3], cx);
    confirm_start(&player, &events, cx);
    let (requests, receiver) = unbounded_channel();
    let _session = cx.update(|_, cx| {
        MediaSession::with_sink(Box::new(DiscardSink), receiver, player.clone(), cx)
    });

    send(&requests, MprisRequest::Pause, cx);
    assert!(!is_playing(&player, cx));
    send(&requests, MprisRequest::Play, cx);
    assert!(is_playing(&player, cx));
    send(&requests, MprisRequest::TogglePlay, cx);
    assert!(!is_playing(&player, cx));
    send(&requests, MprisRequest::TogglePlay, cx);
    send(&requests, MprisRequest::SetVolume { volume: 7. }, cx);
    assert_eq!(player.read_with(cx, |player, _| player.volume()), 1.);
    send(&requests, MprisRequest::SetVolume { volume: 0.25 }, cx);
    assert_eq!(player.read_with(cx, |player, _| player.volume()), 0.25);
    send(&requests, MprisRequest::SetShuffle { enabled: true }, cx);
    send(&requests, MprisRequest::SetShuffle { enabled: true }, cx);
    assert!(player.read_with(cx, |player, _| player.is_shuffled()));
    send(&requests, MprisRequest::SetLoopMode { mode: 2 }, cx);
    assert_eq!(
        player.read_with(cx, |player, _| player.repeat()),
        Repeat::One
    );
    send(&requests, MprisRequest::Stop, cx);
    assert!(!is_playing(&player, cx));
}

#[gpui_kit::test]
fn the_next_and_previous_keys_change_the_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
    let (requests, receiver) = unbounded_channel();
    let _session = cx.update(|_, cx| {
        MediaSession::with_sink(Box::new(DiscardSink), receiver, player.clone(), cx)
    });

    requests.send(MprisRequest::Next).unwrap();
    wait_until(cx, |_| playback_requests(&server) == 2);
    assert_eq!(current_id(&player, cx), Some(2));

    requests.send(MprisRequest::Previous).unwrap();
    wait_until(cx, |_| playback_requests(&server) == 3);
    assert_eq!(current_id(&player, cx), Some(1));
}

fn record_seeks(player: &Entity<Player>, cx: &mut VisualTestContext) -> Rc<RefCell<Vec<f32>>> {
    let positions = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&positions);
    cx.update(|_, cx| {
        cx.subscribe(player, move |_, event: &Seeked, _| {
            sink.borrow_mut().push(event.position_secs)
        })
        .detach()
    });
    positions
}

fn start_session<'a>(
    ids: &[u64],
    cx: &'a mut TestAppContext,
) -> (
    Entity<Player>,
    UnboundedSender<MprisRequest>,
    Entity<MediaSession>,
    FakeTidal,
    &'a mut VisualTestContext,
) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    play(&player, ids, cx);
    confirm_start(&player, &events, cx);
    let (requests, receiver) = unbounded_channel();
    let session = cx.update(|_, cx| {
        MediaSession::with_sink(Box::new(DiscardSink), receiver, player.clone(), cx)
    });
    (player, requests, session, server, cx)
}

#[gpui_kit::test]
fn seeking_past_the_end_acts_as_next(cx: &mut TestAppContext) {
    let (player, requests, _session, server, cx) = start_session(&[1, 2], cx);
    let seeks = record_seeks(&player, cx);
    requests
        .send(MprisRequest::Seek { offset_secs: 500. })
        .unwrap();
    wait_until(cx, |_| playback_requests(&server) == 2);

    assert_eq!(current_id(&player, cx), Some(2));
    assert!(seeks.borrow().is_empty());
}

#[gpui_kit::test]
fn a_seek_before_the_start_clamps_to_zero(cx: &mut TestAppContext) {
    let (player, requests, _session, _server, cx) = start_session(&[1], cx);
    let seeks = record_seeks(&player, cx);

    send(&requests, MprisRequest::Seek { offset_secs: -50. }, cx);

    assert_eq!(*seeks.borrow(), [0.]);
}

#[gpui_kit::test]
fn a_position_outside_the_track_does_nothing(cx: &mut TestAppContext) {
    let (player, requests, _session, _server, cx) = start_session(&[1, 2], cx);
    let seeks = record_seeks(&player, cx);

    for position_secs in [-5., 500.] {
        let request = MprisRequest::SetPosition {
            track_id: 1,
            position_secs,
        };
        send(&requests, request, cx);
    }

    assert!(seeks.borrow().is_empty());
    assert_eq!(current_id(&player, cx), Some(1));
}

#[gpui_kit::test]
fn a_position_for_another_track_is_ignored(cx: &mut TestAppContext) {
    let (player, requests, _session, _server, cx) = start_session(&[1, 2], cx);
    let seeks = record_seeks(&player, cx);

    send(
        &requests,
        MprisRequest::SetPosition {
            track_id: 2,
            position_secs: 10.,
        },
        cx,
    );
    assert!(seeks.borrow().is_empty());

    send(
        &requests,
        MprisRequest::SetPosition {
            track_id: 1,
            position_secs: 10.,
        },
        cx,
    );
    assert_eq!(*seeks.borrow(), [10.]);
    assert_eq!(current_id(&player, cx), Some(1));
}
