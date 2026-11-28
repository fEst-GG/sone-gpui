use std::rc::Rc;

use fake_tidal::FakeTidal;
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use tidal_client::tidal_api::TidalTrack;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use super::Privileges;
use crate::auth::check_session;
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, serve_next_stream, wait_until};
use crate::playback::{AudioEvent, PlayEvent, PlayStart, PlaybackSource, Player};
use crate::toast::{ToastKind, Toaster};

struct Fixture {
    player: Entity<Player>,
    events: UnboundedSender<AudioEvent>,
    server: FakeTidal,
}

fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    ids.iter()
        .map(|id| {
            serde_json::from_value(json!({ "id": id, "title": "Song", "duration": 180 })).unwrap()
        })
        .collect()
}

fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    let (events_sender, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let settings = crate::playback::GaplessSettings {
        is_gapless: false,
        is_exclusive: false,
        is_bit_perfect: false,
    };
    player.update(cx, |player, cx| player.apply_gapless_settings(settings, cx));
    cx.update(|cx| Privileges::init(player.clone(), cx));
    let fixture = Fixture {
        player,
        events: events_sender,
        server,
    };
    (fixture, cx.add_empty_window())
}

fn confirm_start(fixture: &Fixture, cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.is_stream_resolved())
    });
    let generation = fixture
        .player
        .read_with(cx, |player, _| player.play_generation());
    let result = Ok(());
    let started = AudioEvent::PlayStarted { generation, result };
    fixture.events.send(started).unwrap();
    cx.run_until_parked();
}

fn sign_in(fixture: &Fixture, cx: &mut VisualTestContext) {
    let session = cx.update(|_, cx| check_session(cx));
    cx.spawn(async move |_| {
        session.await;
    })
    .detach();
    let socket = fixture.server.socket();
    wait_until(cx, |_| socket.connection_count() == 1);
    // The server counts a connection before the client finishes the handshake, and the client
    // keeps only the last claim made until then.
    socket.ping_connections();
    wait_until(cx, |_| socket.pong_count() == 1);
}

fn count_settled_messages(fixture: &Fixture, cx: &mut VisualTestContext) -> usize {
    let connections = fixture.server.socket().connection_count();
    cx.update(|_, cx| AppState::global(cx).privileges.notify_tokens_refreshed());
    wait_until(cx, |_| {
        let socket = fixture.server.socket();
        socket.connection_count() == connections + 1 && socket.closed_count() >= connections
    });
    fixture.server.socket().messages().len()
}

fn play(fixture: &Fixture, ids: &[u64], cx: &mut VisualTestContext) {
    serve_next_stream(&fixture.server);
    fixture.player.update(cx, |player, cx| {
        let source = PlaybackSource {
            kind: "album".into(),
            id: "9".into(),
            name: "Album".into(),
        };
        player.play_queue(make_tracks(ids), 0, source, cx)
    });
    confirm_start(fixture, cx);
}

fn read_sent_types(fixture: &Fixture) -> Vec<String> {
    fixture
        .server
        .socket()
        .messages()
        .iter()
        .map(|text| serde_json::from_str::<serde_json::Value>(text).unwrap()["type"].to_string())
        .collect()
}

fn read_toasts(cx: &mut VisualTestContext) -> Vec<(ToastKind, String)> {
    cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
}

fn make_notification(session_id: &str, name: &str) -> String {
    json!({
        "type": "PRIVILEGED_SESSION_NOTIFICATION",
        "payload": { "sessionId": session_id, "clientDisplayName": name, "startedAt": 1 },
    })
    .to_string()
}

mod claims;
mod other_device;
mod session;
mod takeover;
mod toast_offset;
