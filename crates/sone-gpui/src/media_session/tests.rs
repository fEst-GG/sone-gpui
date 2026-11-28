use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{AppContext, Entity, TestAppContext};
use sone_services::mpris::{MprisCommand, MprisRequest};
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use super::{MediaSession, MprisSink};
use crate::collection::test_support::open_library;
use crate::collection::Library;
use crate::deep_link::DeepLinks;
use crate::main_window::MainWindow;
use crate::maximized_player::MaximizedPlayer;
use crate::mini_player::MiniPlayer;
use crate::playback::{PlaybackSource, Player, Seeked};
use crate::video::VideoPlayer;
use crate::window_chrome::TitleBarMode;

#[derive(Clone, Default)]
struct RecordingSink(Rc<RefCell<Vec<MprisCommand>>>);

impl MprisSink for RecordingSink {
    fn send(&self, command: MprisCommand) {
        self.0.borrow_mut().push(command);
    }
}

impl RecordingSink {
    fn take(&self) -> Vec<MprisCommand> {
        std::mem::take(&mut *self.0.borrow_mut())
    }
}

struct Fixture {
    player: Entity<Player>,
    sink: RecordingSink,
    requests: UnboundedSender<MprisRequest>,
    _session: Entity<MediaSession>,
}

fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    ids.iter()
        .map(|id| {
            serde_json::from_value(
                serde_json::json!({ "id": id, "title": format!("Song {id}"), "duration": 90 }),
            )
            .unwrap()
        })
        .collect()
}

fn open_session(cx: &mut TestAppContext) -> Fixture {
    open_library(cx, |_| {});
    let (_, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let sink = RecordingSink::default();
    let (requests, receiver) = unbounded_channel();
    cx.update(|cx| {
        MaximizedPlayer::init(player.clone(), cx);
        VideoPlayer::init(player.clone(), cx);
    });
    let session = cx
        .update(|cx| MediaSession::with_sink(Box::new(sink.clone()), receiver, player.clone(), cx));
    Fixture {
        player,
        sink,
        requests,
        _session: session,
    }
}

fn play(setup: &Fixture, ids: &[u64], cx: &mut TestAppContext) {
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "P".into(),
    };
    setup.player.update(cx, |player, cx| {
        player.play_queue(make_tracks(ids), 0, source, cx)
    });
}

fn title_of(command: &MprisCommand) -> Option<&str> {
    match command {
        MprisCommand::SetMetadata(metadata) => Some(metadata.title.as_str()),
        _ => None,
    }
}

#[gpui_kit::test]
fn the_initial_state_is_published_once(cx: &mut TestAppContext) {
    let setup = open_session(cx);

    assert_eq!(
        setup.sink.take(),
        [
            MprisCommand::Stop,
            MprisCommand::SetVolume { volume: 1. },
            MprisCommand::SetShuffle { enabled: false },
            MprisCommand::SetLoopStatus { mode: 0 },
            MprisCommand::SetFullscreen { fullscreen: false },
        ]
    );
    setup.player.update(cx, |_, cx| cx.notify());
    assert!(setup.sink.take().is_empty());
}

#[gpui_kit::test]
fn a_started_track_publishes_its_metadata_then_its_status(cx: &mut TestAppContext) {
    let setup = open_session(cx);
    setup.sink.take();

    play(&setup, &[1, 2], cx);

    let commands = setup.sink.take();
    assert_eq!(commands.len(), 2);
    assert_eq!(title_of(&commands[0]), Some("Song 1"));
    assert_eq!(
        commands[1],
        MprisCommand::SetPlaybackStatus { is_playing: true }
    );
}

#[gpui_kit::test]
fn mode_volume_and_seek_changes_are_published(cx: &mut TestAppContext) {
    let setup = open_session(cx);
    play(&setup, &[1, 2], cx);
    setup.sink.take();

    setup.player.update(cx, |player, cx| player.toggle_play(cx));
    setup
        .player
        .update(cx, |player, cx| player.toggle_shuffle(cx));
    setup
        .player
        .update(cx, |player, cx| player.cycle_repeat(cx));
    setup
        .player
        .update(cx, |player, cx| player.set_volume(0.5, cx));
    setup.player.update(cx, |_, cx| {
        cx.emit(Seeked {
            position_secs: 12.5,
        })
    });

    assert_eq!(
        setup.sink.take(),
        [
            MprisCommand::SetPlaybackStatus { is_playing: false },
            MprisCommand::SetShuffle { enabled: true },
            MprisCommand::SetLoopStatus { mode: 1 },
            MprisCommand::SetVolume { volume: 0.5 },
            MprisCommand::Seeked {
                position_secs: 12.5
            },
        ]
    );
}

#[gpui_kit::test]
fn opening_and_closing_the_maximized_player_is_published_as_fullscreen(cx: &mut TestAppContext) {
    let setup = open_session(cx);
    play(&setup, &[1], cx);
    setup.sink.take();
    let state = cx.update(|cx| MaximizedPlayer::global(cx));

    state.update(cx, |state, cx| state.set_open(true, cx));
    assert_eq!(
        setup.sink.take(),
        [MprisCommand::SetFullscreen { fullscreen: true }]
    );

    state.update(cx, |state, cx| state.set_open(false, cx));
    assert_eq!(
        setup.sink.take(),
        [MprisCommand::SetFullscreen { fullscreen: false }]
    );
}

#[gpui_kit::test]
fn a_tidal_link_opened_over_mpris_reaches_the_deep_links(cx: &mut TestAppContext) {
    let fixture = open_session(cx);

    fixture
        .requests
        .send(MprisRequest::OpenUri {
            uri: "tidal://album/7".into(),
        })
        .unwrap();
    cx.run_until_parked();

    let pending =
        cx.update(|cx| DeepLinks::global(cx).update(cx, |deep_links, _| deep_links.take_pending()));
    assert_eq!(pending.as_deref(), Some("tidal://album/7"));
}

#[gpui_kit::test]
fn a_tidal_link_opened_over_mpris_shows_the_main_layout(cx: &mut TestAppContext) {
    let fixture = open_session(cx);
    play(&fixture, &[1], cx);
    let player = fixture.player.clone();
    cx.update(|cx| {
        MiniPlayer::init(player.clone(), cx);
        MainWindow::init(player, TitleBarMode::Native, true, cx);
        MainWindow::show(cx);
        MiniPlayer::global(cx).update(cx, |mini, cx| mini.open(cx));
    });
    cx.run_until_parked();

    fixture
        .requests
        .send(MprisRequest::OpenUri {
            uri: "tidal://album/7".into(),
        })
        .unwrap();
    cx.run_until_parked();

    assert!(!cx.update(|cx| MiniPlayer::global(cx).read(cx).is_open()));
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
}

#[gpui_kit::test]
fn stopping_publishes_the_stopped_status(cx: &mut TestAppContext) {
    let setup = open_session(cx);
    play(&setup, &[1, 2], cx);
    setup.sink.take();

    setup.requests.send(MprisRequest::Stop).unwrap();
    cx.run_until_parked();

    assert_eq!(setup.sink.take(), [MprisCommand::Stop]);
}

#[gpui_kit::test]
fn a_heart_toggle_republishes_the_metadata_with_the_rating(cx: &mut TestAppContext) {
    let setup = open_session(cx);
    play(&setup, &[1, 2], cx);
    setup.sink.take();

    cx.update(|cx| {
        Library::global(cx).update(cx, |library, cx| {
            library
                .set_favorite(FavoriteKind::Track, "1", None, true, cx)
                .detach()
        })
    });

    let commands = setup.sink.take();
    assert_eq!(commands.len(), 2);
    let MprisCommand::SetMetadata(metadata) = &commands[0] else {
        panic!("{commands:?}");
    };
    assert_eq!(metadata.user_rating, Some(1.));
    assert_eq!(
        commands[1],
        MprisCommand::SetPlaybackStatus { is_playing: true }
    );
}

#[gpui_kit::test]
fn an_open_video_is_what_mpris_shows_and_controls(cx: &mut TestAppContext) {
    let setup = open_session(cx);
    play(&setup, &[1], cx);
    setup.sink.take();
    let video: TidalTrack = serde_json::from_value(serde_json::json!({
        "id": 9, "title": "Clip", "duration": 100, "itemType": "video",
    }))
    .unwrap();

    cx.update(|cx| VideoPlayer::open_global(video, cx));
    cx.run_until_parked();

    assert!(setup
        .sink
        .take()
        .iter()
        .any(|command| title_of(command) == Some("Clip")));
    let video_player = cx.update(|cx| VideoPlayer::global(cx));
    setup
        .requests
        .send(MprisRequest::SetFullscreen { fullscreen: true })
        .unwrap();
    cx.run_until_parked();
    assert!(video_player.read_with(cx, |video_player, _| video_player.is_maximized()));
    setup.requests.send(MprisRequest::Stop).unwrap();
    cx.run_until_parked();

    assert!(!video_player.read_with(cx, |video_player, _| video_player.is_open()));
    let current_id = setup
        .player
        .read_with(cx, |player, _| player.current_track().map(|track| track.id));
    assert_eq!(current_id, Some(1));
    assert!(setup
        .sink
        .take()
        .iter()
        .any(|command| title_of(command) == Some("Song 1")));
}
