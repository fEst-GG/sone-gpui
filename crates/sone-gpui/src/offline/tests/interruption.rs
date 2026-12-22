use fake_tidal::{FakeMedia, FakeTidal, Fault};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use sone_net::ProxySettings;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use super::failures::{confirm_start, disable_gapless, open_streaming_player, play, toasts};
use super::gapless::{calls, current_id};
use super::playback::finish_start;
use crate::collection::test_support::{
    connect_library, fail_next_stream, serve_next_preview_stream, wait_until,
};
use crate::playback::{AudioCall, AudioEvent, Player};
use crate::reports::test_support::RecordingSink;
use crate::reports::PlayReports;
use crate::settings::AppSettings;

const INTERRUPTION_SECS: f32 = 70.;

struct Fixture<'a> {
    server: FakeTidal,
    player: Entity<Player>,
    events: UnboundedSender<AudioEvent>,
    sink: RecordingSink,
    _reports: Entity<PlayReports>,
    cx: &'a mut VisualTestContext,
}

fn start_track(cx: &mut TestAppContext) -> Fixture<'_> {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    disable_gapless(&player, cx);
    let sink = RecordingSink::default();
    let (_notices, receiver) = unbounded_channel();
    let _reports = cx.update(|_, cx| {
        PlayReports::with_sink(Box::new(sink.clone()), receiver, player.clone(), cx)
    });
    play(&player, &[1, 2], cx);
    confirm_start(&player, &events, cx);
    sink.take();
    Fixture {
        server,
        player,
        events,
        sink,
        _reports,
        cx,
    }
}

impl Fixture<'_> {
    fn interrupt_at(&mut self, position_secs: f32, cause: &str) {
        self.player.update(self.cx, |player, cx| {
            player.force_position(position_secs, true, cx)
        });
        let payload =
            format!(r#"{{"kind":"playback_error","message":"Not Found","cause":"{cause}"}}"#);
        let name = "audio-error".into();
        self.events
            .send(AudioEvent::Pipeline { name, payload })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn press_play(&mut self) -> Option<f32> {
        let play_count = list_start_secs(self.cx).len();
        self.player
            .update(self.cx, |player, cx| player.toggle_play(cx));
        wait_until(self.cx, |cx| list_start_secs(cx).len() > play_count);
        finish_start(&self.player, &self.events, Ok(()), self.cx);
        list_start_secs(self.cx).pop().flatten()
    }
}

fn list_start_secs(cx: &mut VisualTestContext) -> Vec<Option<f32>> {
    calls(cx)
        .into_iter()
        .filter_map(|call| match call {
            AudioCall::Play { start_secs, .. } => Some(start_secs),
            _ => None,
        })
        .collect()
}

#[gpui_kit::test]
fn play_continues_an_interrupted_track_as_the_same_listen(cx: &mut TestAppContext) {
    let mut fixture = start_track(cx);

    fixture.interrupt_at(INTERRUPTION_SECS, "network");

    assert!(fixture
        .player
        .read_with(fixture.cx, |player, _| player.is_stopped()));
    assert_eq!(fixture.sink.take(), ["paused 70"]);
    assert_eq!(fixture.press_play(), Some(INTERRUPTION_SECS));
    assert_eq!(fixture.sink.take(), ["resumed 70", "seeked 70"]);
}

#[gpui_kit::test]
fn an_interruption_at_either_edge_of_a_track_starts_it_over(cx: &mut TestAppContext) {
    let mut fixture = start_track(cx);
    for position_secs in [0.8, 178.5] {
        fixture.interrupt_at(position_secs, "network");
        assert_eq!(
            fixture.press_play(),
            None,
            "interrupted at {position_secs}s"
        );
        assert_eq!(fixture.sink.take(), ["stopped", "started 1 chosen"]);
    }
}

#[gpui_kit::test]
fn a_seek_while_interrupted_moves_the_resume_point(cx: &mut TestAppContext) {
    let mut fixture = start_track(cx);
    fixture.interrupt_at(INTERRUPTION_SECS, "network");

    fixture
        .player
        .update(fixture.cx, |player, cx| player.seek(120., cx));

    assert_eq!(fixture.press_play(), Some(120.));
}

#[gpui_kit::test]
fn choosing_a_track_after_an_interruption_starts_it_over(cx: &mut TestAppContext) {
    let mut fixture = start_track(cx);
    for track_id in [1, 2] {
        fixture.interrupt_at(INTERRUPTION_SECS, "network");
        fixture.sink.take();

        play(&fixture.player, &[track_id], fixture.cx);
        confirm_start(&fixture.player, &fixture.events, fixture.cx);

        assert_eq!(list_start_secs(fixture.cx).pop(), Some(None));
        let start_report = format!("started {track_id} chosen");
        assert_eq!(fixture.sink.take(), ["stopped".to_string(), start_report]);
    }
}

#[gpui_kit::test]
fn a_video_closes_an_interrupted_listen(cx: &mut TestAppContext) {
    let mut fixture = start_track(cx);
    fixture.interrupt_at(INTERRUPTION_SECS, "network");
    fixture.sink.take();

    fixture
        .player
        .update(fixture.cx, |player, cx| player.suspend(cx));

    assert_eq!(fixture.sink.take(), ["stopped"]);
    assert_eq!(fixture.press_play(), Some(INTERRUPTION_SECS));
}

#[gpui_kit::test]
fn the_resume_point_outlives_a_resume_that_fails(cx: &mut TestAppContext) {
    let mut fixture = start_track(cx);
    fixture.interrupt_at(INTERRUPTION_SECS, "network");
    let fault = Fault::Status(500, "{}".into());
    fail_next_stream(&fixture.server, fault.clone());
    fixture.server.fail_next("GET", "playbackinfo", fault);

    fixture
        .player
        .update(fixture.cx, |player, cx| player.toggle_play(cx));
    let player = fixture.player.clone();
    wait_until(fixture.cx, |cx| {
        player.read_with(cx, |player, _| player.is_stopped())
    });

    assert_eq!(fixture.press_play(), Some(INTERRUPTION_SECS));
    assert_eq!(
        fixture.sink.take(),
        ["paused 70", "paused 70", "resumed 70", "seeked 70"]
    );
}

#[gpui_kit::test]
fn the_resume_point_outlives_an_error_before_the_resumed_audio_plays(cx: &mut TestAppContext) {
    let mut fixture = start_track(cx);
    fixture.interrupt_at(INTERRUPTION_SECS, "network");
    fixture
        .player
        .update(fixture.cx, |player, cx| player.toggle_play(cx));
    let player = fixture.player.clone();
    wait_until(fixture.cx, |cx| {
        player.read_with(cx, |player, _| player.is_stream_resolved())
    });
    let payload = r#"{"kind":"playback_error","cause":"network"}"#.into();
    let name = "audio-error".into();
    fixture
        .events
        .send(AudioEvent::Pipeline { name, payload })
        .unwrap();

    confirm_start(&fixture.player, &fixture.events, fixture.cx);

    assert!(fixture
        .player
        .read_with(fixture.cx, |player, _| player.is_stopped()));
    assert_eq!(fixture.press_play(), Some(INTERRUPTION_SECS));
}

#[gpui_kit::test]
fn an_interruption_behind_a_proxy_points_at_its_settings(cx: &mut TestAppContext) {
    let mut fixture = start_track(cx);
    let player = fixture.player.clone();
    fixture.cx.update(|_, cx| {
        AppSettings::init(player, cx);
        AppSettings::global(cx).update(cx, |settings, cx| {
            let proxy = ProxySettings {
                enabled: true,
                host: "127.0.0.1".into(),
                port: 1,
                ..Default::default()
            };
            settings.set_proxy(proxy, cx);
        });
    });
    wait_until(fixture.cx, |cx| {
        cx.update(|_, cx| AppSettings::global(cx).read(cx).get().proxy.enabled)
    });

    fixture.interrupt_at(INTERRUPTION_SECS, "ended_early");

    let message = "Playback stopped — check your proxy settings";
    assert!(toasts(fixture.cx).contains(&message.to_string()));
}

#[gpui_kit::test]
fn a_preview_shorter_than_its_track_ends_like_a_finished_one(cx: &mut TestAppContext) {
    let mut fixture = start_track(cx);
    let media = FakeMedia {
        is_preview: true,
        ..FakeMedia::generate(1)
    };
    fixture.server.state().media.insert(1, media);
    serve_next_preview_stream(&fixture.server, "FULL_REQUIRES_SUBSCRIPTION");
    play(&fixture.player, &[1, 2], fixture.cx);
    confirm_start(&fixture.player, &fixture.events, fixture.cx);

    fixture.interrupt_at(30., "ended_early");

    assert_eq!(current_id(&fixture.player, fixture.cx), Some(2));
    assert!(!toasts(fixture.cx)
        .iter()
        .any(|message| message.starts_with("Playback stopped")));
}
