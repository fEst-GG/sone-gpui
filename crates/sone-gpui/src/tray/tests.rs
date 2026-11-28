use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::{AppContext, Entity, TestAppContext};
use tidal_client::tidal_api::TidalTrack;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use super::{AppControl, Tray, TrayEvent, TrayRequest, TraySink};
use crate::collection::test_support::connect_library;
use crate::playback::{PlaybackSource, Player};

#[derive(Clone, Default)]
struct RecordingSink(Rc<RefCell<Vec<String>>>);

impl TraySink for RecordingSink {
    fn set_tooltip(&self, text: String) {
        self.0.borrow_mut().push(text);
    }
}

#[derive(Clone, Default)]
struct CountingApp {
    restores: Rc<Cell<u32>>,
    quits: Rc<Cell<u32>>,
}

impl AppControl for CountingApp {
    fn restore_window(&self, _: &mut gpui_kit::App) {
        self.restores.set(self.restores.get() + 1);
    }

    fn quit(&self, _: &mut gpui_kit::App) {
        self.quits.set(self.quits.get() + 1);
    }
}

struct Fixture {
    player: Entity<Player>,
    sink: RecordingSink,
    app: CountingApp,
    events: UnboundedSender<TrayEvent>,
    tray: Entity<Tray>,
    _server: fake_tidal::FakeTidal,
}

fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    ids.iter()
        .map(|id| {
            serde_json::from_value(serde_json::json!({
                "id": id, "title": format!("Song {id}"), "duration": 90,
                "artist": { "id": 1, "name": "Main" },
            }))
            .unwrap()
        })
        .collect()
}

fn open(is_minimize_enabled: bool, cx: &mut TestAppContext) -> Fixture {
    let server = connect_library(cx, |_| {});
    let (_, audio_events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(audio_events, 1., "LOSSLESS".into(), false, cx));
    let sink = RecordingSink::default();
    let app = CountingApp::default();
    let (events, receiver) = unbounded_channel();
    let tray = cx.update(|cx| {
        Tray::with_parts(
            Box::new(sink.clone()),
            Box::new(app.clone()),
            receiver,
            is_minimize_enabled,
            player.clone(),
            cx,
        )
    });
    Fixture {
        player,
        sink,
        app,
        events,
        tray,
        _server: server,
    }
}

fn send(fixture: &Fixture, event: TrayEvent, cx: &mut TestAppContext) {
    fixture.events.send(event).unwrap();
    cx.run_until_parked();
}

fn play(fixture: &Fixture, ids: &[u64], cx: &mut TestAppContext) {
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "P".into(),
    };
    fixture.player.update(cx, |player, cx| {
        player.play_queue(make_tracks(ids), 0, source, cx)
    });
}

fn current_id(fixture: &Fixture, cx: &mut TestAppContext) -> Option<u64> {
    fixture
        .player
        .read_with(cx, |player, _| player.current_track().map(|track| track.id))
}

fn keeps_app_alive(fixture: &Fixture, cx: &mut TestAppContext) -> bool {
    cx.update(|cx| {
        cx.set_global(super::ActiveTray {
            tray: fixture.tray.clone(),
        });
        Tray::keeps_app_alive(cx)
    })
}

#[gpui_kit::test]
fn the_tooltip_follows_the_current_track_once_the_tray_is_registered(cx: &mut TestAppContext) {
    let fixture = open(true, cx);
    play(&fixture, &[1, 2], cx);
    assert!(fixture.sink.0.borrow().is_empty());

    send(&fixture, TrayEvent::Registered, cx);
    fixture.player.update(cx, |player, cx| player.play_next(cx));
    fixture.player.update(cx, |player, cx| player.sign_out(cx));

    let expected = ["Song 1 — Main", "Song 2 — Main", "Sone"];
    assert_eq!(*fixture.sink.0.borrow(), expected);
}

#[gpui_kit::test]
fn the_menu_drives_the_player_and_the_window(cx: &mut TestAppContext) {
    let fixture = open(true, cx);
    play(&fixture, &[1, 2], cx);

    send(&fixture, TrayEvent::Request(TrayRequest::NextTrack), cx);
    assert_eq!(current_id(&fixture, cx), Some(2));
    send(&fixture, TrayEvent::Request(TrayRequest::PreviousTrack), cx);
    assert_eq!(current_id(&fixture, cx), Some(1));
    let is_playing = |cx: &mut TestAppContext| fixture.player.read_with(cx, |p, _| p.is_playing());
    let before = is_playing(cx);
    send(&fixture, TrayEvent::Request(TrayRequest::TogglePlay), cx);
    assert_ne!(is_playing(cx), before);
    send(&fixture, TrayEvent::Request(TrayRequest::Show), cx);
    assert_eq!(fixture.app.restores.get(), 1);
}

#[gpui_kit::test]
fn the_quit_item_quits_the_app(cx: &mut TestAppContext) {
    let fixture = open(true, cx);
    send(&fixture, TrayEvent::Request(TrayRequest::Quit), cx);

    assert_eq!(fixture.app.quits.get(), 1);
}

#[gpui_kit::test]
fn the_app_outlives_its_window_only_with_the_setting_and_a_registered_tray(
    cx: &mut TestAppContext,
) {
    let enabled = open(true, cx);
    assert!(!keeps_app_alive(&enabled, cx));
    send(&enabled, TrayEvent::Registered, cx);
    assert!(keeps_app_alive(&enabled, cx));
    send(&enabled, TrayEvent::Failed, cx);
    assert!(!keeps_app_alive(&enabled, cx));

    let disabled = open(false, cx);
    send(&disabled, TrayEvent::Registered, cx);
    assert!(!keeps_app_alive(&disabled, cx));
}

#[test]
fn the_bundled_icon_decodes() {
    assert!(sone_services::tray::TrayIcon::from_png(super::ICON).is_ok());
}

#[gpui_kit::test]
fn a_tray_that_fails_with_no_window_open_brings_the_window_back(cx: &mut TestAppContext) {
    let fixture = open(true, cx);
    send(&fixture, TrayEvent::Registered, cx);
    assert_eq!(fixture.app.restores.get(), 0);

    send(&fixture, TrayEvent::Failed, cx);

    assert_eq!(fixture.app.restores.get(), 1);
}

// The lockfile lists tokio under zbus 6 for a weak feature that nothing
// enables, so only the resolved graph tells whether zbus is built on tokio.
#[test]
fn zbus_works_without_a_tokio_runtime() {
    let output = std::process::Command::new(env!("CARGO"))
        .args(["tree", "--locked", "--offline", "--edges", "normal"])
        .args(["--invert", "tokio", "--prefix", "none"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let dependents = String::from_utf8(output.stdout).unwrap();
    assert!(dependents.lines().any(|line| line.starts_with("tokio v")));
    assert!(
        !dependents.lines().any(|line| line.starts_with("zbus v")),
        "{dependents}"
    );
}

#[gpui_kit::test]
fn play_and_pause_from_the_menu_go_to_an_open_video(cx: &mut TestAppContext) {
    let fixture = open(true, cx);
    play(&fixture, &[1], cx);
    let video = make_tracks(&[9]).remove(0);
    cx.update(|cx| {
        crate::video::VideoPlayer::init(fixture.player.clone(), cx);
        crate::video::VideoPlayer::open_global(video, cx);
    });
    cx.run_until_parked();

    send(&fixture, TrayEvent::Request(TrayRequest::TogglePlay), cx);

    assert!(fixture
        .player
        .read_with(cx, |player, _| player.is_stopped()));
    assert!(cx.update(|cx| crate::video::VideoPlayer::global(cx).read(cx).is_open()));
}
