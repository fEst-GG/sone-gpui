use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use sone_services::overlay::OverlayStatus;
use tidal_client::tidal_api::TidalTrack;

use super::Overlay;
use crate::appearance::{apply_theme, DEFAULT_THEME, PRESET_THEMES};
use crate::collection::test_support::{open_library, wait_until};
use crate::playback::{PlaybackSource, Player};
use crate::settings::AppSettings;

const READ_TIMEOUT: Duration = Duration::from_secs(5);

struct Fixture {
    player: Entity<Player>,
    settings: Entity<AppSettings>,
    overlay: Entity<Overlay>,
}

fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    cx.update(|cx| Overlay::init(player.clone(), cx));
    let settings = cx.update(|cx| AppSettings::global(cx));
    let overlay = cx.update(|cx| Overlay::global(cx));
    let fixture = Fixture {
        player,
        settings,
        overlay,
    };
    (fixture, cx.add_empty_window())
}

fn enable(fixture: &Fixture, port: u16, cx: &mut VisualTestContext) {
    fixture.settings.update(cx, |settings, cx| {
        settings.set_overlay_port(port, cx);
        settings.set_overlay_enabled(true, cx);
    });
}

fn read_status(fixture: &Fixture, cx: &mut VisualTestContext) -> OverlayStatus {
    fixture
        .overlay
        .read_with(cx, |overlay, _| overlay.status().clone())
}

fn wait_for_url(fixture: &Fixture, cx: &mut VisualTestContext) -> String {
    wait_until(cx, |cx| {
        matches!(read_status(fixture, cx), OverlayStatus::Running { .. })
    });
    let OverlayStatus::Running { url } = read_status(fixture, cx) else {
        unreachable!();
    };
    url
}

fn connect(url: &str, path: &str) -> TcpStream {
    let authority = url
        .trim_start_matches("http://")
        .trim_end_matches("/overlay");
    let mut stream = TcpStream::connect(authority).unwrap();
    stream.set_read_timeout(Some(READ_TIMEOUT)).unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    stream
}

fn fetch(url: &str, path: &str) -> String {
    let mut response = String::new();
    connect(url, path).read_to_string(&mut response).unwrap();
    response
}

fn read_until(stream: &mut TcpStream, needle: &str) -> String {
    let mut received = String::new();
    let mut buffer = [0u8; 1024];
    while !received.contains(needle) {
        let count = stream.read(&mut buffer).unwrap();
        assert_ne!(count, 0, "the stream ended before {needle:?}: {received}");
        received.push_str(&String::from_utf8_lossy(&buffer[..count]));
    }
    received
}

fn make_tracks() -> Vec<TidalTrack> {
    serde_json::from_value(serde_json::json!([{
        "id": 7, "title": "Song", "version": "Live", "duration": 200,
        "artist": { "id": 1, "name": "Main" },
        "album": { "id": 9, "title": "Album", "cover": "ab-cd" },
    }]))
    .unwrap()
}

fn play(fixture: &Fixture, cx: &mut VisualTestContext) {
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "source".into(),
        name: "Source".into(),
    };
    fixture.player.update(cx, |player, cx| {
        player.play_queue(make_tracks(), 0, source, cx)
    });
}

#[gpui_kit::test]
fn the_settings_toggle_starts_and_stops_the_server(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    assert_eq!(read_status(&fixture, cx), OverlayStatus::Stopped);

    enable(&fixture, 0, cx);
    let url = wait_for_url(&fixture, cx);
    assert!(url.starts_with("http://127.0.0.1:") && url.ends_with("/overlay"));
    assert!(fetch(&url, "/overlay").starts_with("HTTP/1.1 200"));

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_overlay_enabled(false, cx));
    wait_until(cx, |cx| read_status(&fixture, cx) == OverlayStatus::Stopped);
    let authority = url
        .trim_start_matches("http://")
        .trim_end_matches("/overlay");
    assert!(TcpStream::connect(authority).is_err());
}

#[gpui_kit::test]
fn the_state_follows_the_player(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    enable(&fixture, 0, cx);
    let url = wait_for_url(&fixture, cx);

    play(&fixture, cx);
    let playing = fetch(&url, "/overlay/state");

    for expected in [
        r#""title":"Song (Live)""#,
        r#""artist":"Main""#,
        r#""album":"Album""#,
        r#""coverUrl":"https://resources.tidal.com/images/ab/cd/640x640.jpg""#,
        r#""durationSeconds":200.0"#,
    ] {
        assert!(
            playing.contains(expected),
            "{expected} is missing: {playing}"
        );
    }
    fixture.player.update(cx, |player, cx| player.stop(cx));
    assert!(fetch(&url, "/overlay/state").contains(r#""title":"""#));
}

#[gpui_kit::test]
fn a_player_change_is_pushed_to_the_event_stream(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    enable(&fixture, 0, cx);
    let url = wait_for_url(&fixture, cx);
    let mut events = connect(&url, "/overlay/events");
    read_until(&mut events, "200");

    play(&fixture, cx);

    let received = read_until(&mut events, r#""title":"Song (Live)""#);
    assert!(received.contains("event: state"));
}

#[gpui_kit::test]
fn the_theme_css_follows_the_current_theme(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    enable(&fixture, 0, cx);
    let url = wait_for_url(&fixture, cx);
    assert!(fetch(&url, "/overlay/theme.css").contains("--th-accent: #00FFFF;"));
    let mut events = connect(&url, "/overlay/events");
    read_until(&mut events, "200");

    cx.update(|_, cx| apply_theme(PRESET_THEMES[1], cx));

    read_until(&mut events, "event: theme");
    let css = fetch(&url, "/overlay/theme.css");
    assert!(css.contains("--th-accent: #A855F7;") && css.contains("--th-bg-base: #130F1A;"));
}

#[gpui_kit::test]
fn a_busy_port_is_reported_as_a_failure(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let blocker = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = blocker.local_addr().unwrap().port();

    enable(&fixture, port, cx);

    wait_until(cx, |cx| {
        matches!(read_status(&fixture, cx), OverlayStatus::Failed { .. })
    });
    assert_eq!(
        read_status(&fixture, cx),
        OverlayStatus::Failed {
            message: format!("Port {port} is already in use")
        }
    );
}
