mod catalog;
mod edits;
mod library;
mod lifecycle;
mod player;
mod sources;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use fake_tidal::FakeTidal;
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};
use sone_services::mcp::McpStatus;
use tidal_client::tidal_api::TidalTrack;

use super::McpHost;
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, open_library, wait_until};
use crate::playback::{PlaybackSource, Player};
use crate::settings::AppSettings;
use crate::toast::{ToastKind, Toaster};

const READ_TIMEOUT: Duration = Duration::from_secs(10);
pub(super) const ROAD_UUID: &str = "5f1c0e2a-7b3d-4c8e-9a6f-1d2e3f4a5b6c";
pub(super) const OTHER_UUID: &str = "8a9b0c1d-2e3f-4a5b-8c6d-7e8f9a0b1c2d";
pub(super) const NIGHT_UUID: &str = "c3d4e5f6-a7b8-4c9d-8e0f-1a2b3c4d5e6f";
pub(super) const MIX_ID: &str = "0011e4b5e5b8a0b8f0e5c9a2d6e3a1";

pub(super) struct Fixture {
    pub(super) player: Entity<Player>,
    pub(super) settings: Entity<AppSettings>,
    pub(super) host: Entity<McpHost>,
}

pub(super) fn break_settings_file(cx: &mut TestAppContext) {
    let path = cx.update(|cx| AppState::global(cx).settings_file.path().to_path_buf());
    std::fs::write(&path, b"SONE\x01 foreign").unwrap();
}

fn open_host(
    cx: &mut TestAppContext,
    port: u16,
    is_settings_writable: bool,
) -> (Fixture, &mut VisualTestContext) {
    cx.update(|cx| {
        AppState::global(cx)
            .settings_file
            .update(|settings| {
                settings.mcp_port = port;
                settings.mcp_enabled = true;
            })
            .unwrap()
    });
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    if !is_settings_writable {
        break_settings_file(cx);
    }
    cx.update(|cx| McpHost::init(player.clone(), cx));
    let settings = cx.update(|cx| AppSettings::global(cx));
    let host = cx.update(|cx| McpHost::global(cx));
    let fixture = Fixture {
        player,
        settings,
        host,
    };
    (fixture, cx.add_empty_window())
}

pub(super) fn connect(cx: &mut TestAppContext) -> (Fixture, FakeTidal, &mut VisualTestContext) {
    connect_on(cx, 0)
}

pub(super) fn connect_on(
    cx: &mut TestAppContext,
    port: u16,
) -> (Fixture, FakeTidal, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    let (fixture, cx) = open_host(cx, port, true);
    (fixture, server, cx)
}

pub(super) fn open_unwritable(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    open_library(cx, |_| {});
    open_host(cx, 0, false)
}

pub(super) fn open_signed_out(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    open_library(cx, |_| {});
    open_host(cx, 0, true)
}

pub(super) fn read_status(fixture: &Fixture, cx: &mut VisualTestContext) -> McpStatus {
    fixture.host.read_with(cx, |host, _| host.status().clone())
}

pub(super) fn wait_for_url(fixture: &Fixture, cx: &mut VisualTestContext) -> String {
    wait_until(cx, |cx| {
        matches!(read_status(fixture, cx), McpStatus::Running { .. })
    });
    let McpStatus::Running { url } = read_status(fixture, cx) else {
        unreachable!();
    };
    url
}

pub(super) fn post(url: &str, body: &Value, cx: &mut VisualTestContext) -> (u16, String) {
    let rest = url.trim_start_matches("http://");
    let (authority, path) = rest.split_once('/').unwrap();
    let (authority, path) = (authority.to_string(), format!("/{path}"));
    let body = body.to_string();
    let exchange = std::thread::spawn(move || -> std::io::Result<String> {
        let mut stream = TcpStream::connect(&authority)?;
        stream.set_read_timeout(Some(READ_TIMEOUT))?;
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes())?;
        let mut response = String::new();
        stream.read_to_string(&mut response)?;
        Ok(response)
    });
    wait_until(cx, |_| exchange.is_finished());
    let response = exchange.join().unwrap().unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, body.to_string())
}

pub(super) fn is_reachable(url: &str) -> bool {
    let authority = url.trim_start_matches("http://").split('/').next().unwrap();
    TcpStream::connect(authority).is_ok()
}

pub(super) fn call(
    fixture: &Fixture,
    name: &str,
    arguments: Value,
    cx: &mut VisualTestContext,
) -> Value {
    let url = wait_for_url(fixture, cx);
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": name, "arguments": arguments },
    });
    let (status, reply) = post(&url, &body, cx);
    assert_eq!(status, 200, "{reply}");
    serde_json::from_str(&reply).unwrap()
}

pub(super) fn read_result(reply: &Value) -> Value {
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    let text = reply["result"]["content"][0]["text"].as_str().unwrap();
    serde_json::from_str(text).unwrap()
}

pub(super) fn read_failure(reply: &Value) -> String {
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string()
}

pub(super) fn read_error_code(reply: &Value) -> i64 {
    reply["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("{reply}"))
}

pub(super) fn describe_track(id: u64) -> Value {
    json!({
        "id": id,
        "title": format!("Song {id}"),
        "duration": 200,
        "artist": { "id": 3, "name": "Artist" },
        "album": { "id": 9, "title": "Album 9" },
    })
}

pub(super) fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    let tracks = ids.iter().map(|id| describe_track(*id));
    tracks
        .map(|track| serde_json::from_value(track).unwrap())
        .collect()
}

pub(super) fn serve_page(server: &FakeTidal, path: &str, body: Value) {
    server.state().pages.insert(path.into(), body);
}

pub(super) fn serve_tracks(server: &FakeTidal, ids: &[u64]) {
    for id in ids {
        serve_page(server, &format!("/v1/tracks/{id}"), describe_track(*id));
    }
}

pub(super) fn list_toasts(cx: &mut VisualTestContext) -> Vec<(ToastKind, String)> {
    cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
}

pub(super) fn play(fixture: &Fixture, ids: &[u64], cx: &mut VisualTestContext) {
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "Road".into(),
    };
    fixture.player.update(cx, |player, cx| {
        player.play_queue(make_tracks(ids), 0, source, cx);
        player.force_position(42., true, cx);
    });
}

pub(super) fn list_queue(
    fixture: &Fixture,
    cx: &mut VisualTestContext,
) -> (Option<u64>, Vec<u64>, Vec<u64>) {
    fixture.player.read_with(cx, |player, _| {
        let manual = player.manual_queue().iter().map(|entry| entry.track.id);
        let context = player.context_queue().iter().map(|entry| entry.track.id);
        (
            player.current_track().map(|track| track.id),
            manual.collect(),
            context.collect(),
        )
    })
}
