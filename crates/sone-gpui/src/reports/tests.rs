use fake_tidal::FakeTidal;
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use tidal_client::tidal_api::TidalTrack;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use super::test_support::{disable_gapless, RecordingSink};
use super::{ActiveReports, PlayReports, ReportNotice};
use crate::collection::test_support::{connect_library, serve_next_stream, wait_until};
use crate::playback::{AudioEvent, PlaybackSource, Player};
use crate::toast::{ToastKind, Toaster};

struct Fixture {
    player: Entity<Player>,
    events: UnboundedSender<AudioEvent>,
    sink: RecordingSink,
    server: FakeTidal,
    notices: UnboundedSender<ReportNotice>,
    _reports: Entity<PlayReports>,
}

fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    ids.iter()
        .map(|id| {
            serde_json::from_value(json!({
                "id": id, "title": "Song", "version": "Live", "duration": 180,
                "isrc": "ISRC1", "trackNumber": 3,
                "artist": { "id": 1, "name": "Main" },
                "artists": [
                    { "id": 1, "name": "Main", "type": "MAIN" },
                    { "id": 2, "name": "Guest", "type": "FEATURED" },
                ],
                "album": { "id": 5, "title": "Album" },
            }))
            .unwrap()
        })
        .collect()
}

fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    let (events_sender, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    disable_gapless(&player, cx);
    let sink = RecordingSink::default();
    let (notices, receiver) = unbounded_channel();
    let reports = cx
        .update(|cx| PlayReports::with_sink(Box::new(sink.clone()), receiver, player.clone(), cx));
    let fixture = Fixture {
        player,
        events: events_sender,
        sink,
        server,
        notices,
        _reports: reports,
    };
    (fixture, cx.add_empty_window())
}

fn source() -> PlaybackSource {
    PlaybackSource {
        kind: "album".into(),
        id: "9".into(),
        name: "Album".into(),
    }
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

fn play(fixture: &Fixture, ids: &[u64], cx: &mut VisualTestContext) {
    serve_next_stream(&fixture.server);
    fixture.player.update(cx, |player, cx| {
        player.play_queue(make_tracks(ids), 0, source(), cx)
    });
    confirm_start(fixture, cx);
}

fn send_pipeline(fixture: &Fixture, name: &str, payload: &str, cx: &mut VisualTestContext) {
    let event = AudioEvent::Pipeline {
        name: name.into(),
        payload: payload.into(),
    };
    fixture.events.send(event).unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_started_track_carries_what_the_scrobblers_and_discord_need(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);

    play(&fixture, &[1], cx);

    let starts = fixture.sink.starts.borrow();
    let scrobble = &starts[0].scrobble;
    assert_eq!(scrobble.artist, "Main, Guest");
    assert_eq!(scrobble.artist_primary, "Main");
    assert_eq!(scrobble.track, "Song");
    assert_eq!(scrobble.album.as_deref(), Some("Album"));
    assert_eq!(scrobble.duration_secs, 180);
    assert_eq!(scrobble.track_number, Some(3));
    assert_eq!(scrobble.isrc.as_deref(), Some("ISRC1"));
    assert_eq!(scrobble.track_id, Some(1));
    assert!(scrobble.chosen_by_user);
    assert!(scrobble.timestamp > 0);
    let discord = &starts[0].discord;
    assert_eq!(discord.title, "Song (Live)");
    assert_eq!(discord.artist, "Main ft. Guest");
    assert_eq!(discord.album, "Album");
    assert_eq!(discord.url, "tidal://track/1");
    assert_eq!(discord.duration_secs, 180.);
}

#[gpui_kit::test]
fn pause_resume_and_seek_report_the_position(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    play(&fixture, &[1], cx);
    fixture.sink.take();

    fixture.player.update(cx, |player, cx| player.seek(12., cx));
    fixture.player.update(cx, |player, cx| player.pause(cx));
    fixture.player.update(cx, |player, cx| player.resume(cx));

    assert_eq!(
        fixture.sink.take(),
        ["seeked 12", "paused 12", "resumed 12"]
    );
}

#[gpui_kit::test]
fn a_pause_before_the_start_completes_follows_the_start(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    serve_next_stream(&fixture.server);
    fixture.player.update(cx, |player, cx| {
        player.play_queue(make_tracks(&[1]), 0, source(), cx)
    });

    fixture
        .player
        .update(cx, |player, cx| player.toggle_play(cx));
    assert!(fixture.sink.take().is_empty());
    confirm_start(&fixture, cx);

    assert_eq!(fixture.sink.take(), ["started 1 chosen", "paused 0"]);
}

#[gpui_kit::test]
fn a_track_that_fails_to_start_is_never_reported(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    serve_next_stream(&fixture.server);
    fixture.player.update(cx, |player, cx| {
        player.play_queue(make_tracks(&[1]), 0, source(), cx)
    });
    wait_until(cx, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.is_stream_resolved())
    });
    let generation = fixture
        .player
        .read_with(cx, |player, _| player.play_generation());
    let result = Err("the device is gone".to_string());
    fixture
        .events
        .send(AudioEvent::PlayStarted { generation, result })
        .unwrap();
    cx.run_until_parked();

    assert!(fixture.sink.take().is_empty());
}

#[gpui_kit::test]
fn a_track_that_ends_is_finished_then_stopped_before_the_next_starts(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    play(&fixture, &[1, 2], cx);
    fixture.sink.take();

    serve_next_stream(&fixture.server);
    send_pipeline(&fixture, "track-finished", "null", cx);
    confirm_start(&fixture, cx);

    assert_eq!(
        fixture.sink.take(),
        ["finished", "stopped", "started 2 chosen"]
    );
}

#[gpui_kit::test]
fn a_skip_stops_the_old_track_and_a_queued_track_is_not_chosen(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    play(&fixture, &[1, 2, 3], cx);
    fixture.sink.take();

    serve_next_stream(&fixture.server);
    fixture.player.update(cx, |player, cx| player.play_next(cx));
    confirm_start(&fixture, cx);
    fixture
        .player
        .update(cx, |player, cx| player.add_to_queue(make_tracks(&[7]), cx));
    fixture.sink.take();
    serve_next_stream(&fixture.server);
    send_pipeline(&fixture, "track-finished", "null", cx);
    confirm_start(&fixture, cx);

    assert_eq!(
        fixture.sink.take(),
        ["finished", "stopped", "started 7 automatic"]
    );
}

#[gpui_kit::test]
fn a_skip_reports_the_new_track_as_chosen(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    play(&fixture, &[1, 2], cx);
    fixture.sink.take();

    serve_next_stream(&fixture.server);
    fixture.player.update(cx, |player, cx| player.play_next(cx));
    confirm_start(&fixture, cx);

    assert_eq!(fixture.sink.take(), ["stopped", "started 2 chosen"]);
}

#[gpui_kit::test]
fn repeating_one_track_starts_it_again_unchosen(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    play(&fixture, &[1, 2], cx);
    fixture.player.update(cx, |player, cx| {
        player.cycle_repeat(cx);
        player.cycle_repeat(cx);
    });
    fixture.sink.take();

    serve_next_stream(&fixture.server);
    send_pipeline(&fixture, "track-finished", "null", cx);
    confirm_start(&fixture, cx);

    assert_eq!(
        fixture.sink.take(),
        ["finished", "stopped", "started 1 automatic"]
    );
}

#[gpui_kit::test]
fn a_gapless_advance_finishes_the_old_track_and_starts_the_next_unchosen(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    play(&fixture, &[1, 2], cx);
    fixture.sink.take();
    let qid = fixture
        .player
        .read_with(cx, |player, _| player.model().context()[0].qid);

    let payload = format!(r#"{{"trackId":2,"qid":"{qid}"}}"#);
    send_pipeline(&fixture, "track-advanced", &payload, cx);

    assert_eq!(fixture.sink.take(), ["finished", "started 2 automatic"]);
}

#[gpui_kit::test]
fn the_end_of_the_queue_stops_the_play(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    play(&fixture, &[1], cx);
    fixture.sink.take();

    send_pipeline(&fixture, "track-finished", "null", cx);

    assert_eq!(fixture.sink.take(), ["finished", "stopped"]);
}

#[gpui_kit::test]
fn signing_in_again_reaches_the_services(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    cx.update(|_, cx| cx.set_global(ActiveReports(fixture._reports.clone())));

    cx.update(|_, cx| PlayReports::restore_session(cx));

    assert_eq!(fixture.sink.take(), ["signed in"]);
}

#[gpui_kit::test]
fn stopping_ends_the_play_once(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    play(&fixture, &[1], cx);
    fixture.sink.take();

    fixture.player.update(cx, |player, cx| player.stop(cx));
    fixture.player.update(cx, |player, cx| player.stop(cx));

    assert_eq!(fixture.sink.take(), ["stopped"]);
}

#[gpui_kit::test]
fn signing_out_drops_the_play_without_a_stop(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    play(&fixture, &[1], cx);
    fixture.sink.take();

    fixture.player.update(cx, |player, cx| player.sign_out(cx));

    assert_eq!(fixture.sink.take(), ["signed out"]);
}

#[gpui_kit::test]
fn a_rejected_session_ends_the_play_but_does_not_sign_out(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    play(&fixture, &[1], cx);
    fixture.sink.take();

    fixture
        .player
        .update(cx, |player, cx| player.end_session(cx));

    assert_eq!(fixture.sink.take(), ["stopped", "session ended"]);
}

#[gpui_kit::test]
fn quitting_flushes_the_services(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    play(&fixture, &[1], cx);
    fixture.sink.take();

    cx.quit();

    assert_eq!(fixture.sink.take(), ["quit"]);
}

#[gpui_kit::test]
fn an_expired_scrobbler_session_is_announced(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);

    fixture
        .notices
        .send(ReportNotice::AuthError("lastfm".into()))
        .unwrap();
    cx.run_until_parked();

    let messages = cx.update(|_, cx| Toaster::global(cx).read(cx).messages());
    let expected = "Last.fm session expired — reconnect in Scrobbling settings";
    assert_eq!(messages, [(ToastKind::Error, expected.to_string())]);
}
