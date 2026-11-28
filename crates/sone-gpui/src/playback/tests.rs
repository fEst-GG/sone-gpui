use gpui_kit::{AppContext, Entity, TestAppContext};
use tidal_client::tidal_api::TidalTrack;

use super::audio_engine::AudioCall;
use super::{
    AudioEvent, PipelineFailed, PipelineFinished, PlaybackRequested, PlaybackSource, Player,
};
use crate::backend::AppState;
use crate::collection::test_support::open_library;

fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    ids.iter()
        .map(|id| {
            serde_json::from_value(serde_json::json!({ "id": id, "title": "Song", "duration": 1 }))
                .unwrap()
        })
        .collect()
}

pub(super) fn open_player(cx: &mut TestAppContext) -> Entity<Player> {
    open_library(cx, |_| {});
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx))
}

pub(crate) fn make_source() -> PlaybackSource {
    PlaybackSource {
        kind: "playlist".into(),
        id: "source".into(),
        name: "Source".into(),
    }
}

fn play(player: &Entity<Player>, ids: &[u64], cx: &mut TestAppContext) {
    player.update(cx, |player, cx| {
        player.play_queue(make_tracks(ids), 0, make_source(), cx)
    });
}

pub(super) fn list_ids(player: &Entity<Player>, cx: &mut TestAppContext) -> (Vec<u64>, Vec<u64>) {
    player.read_with(cx, |player, _| {
        let ids =
            |entries: &[super::model::QueueEntry]| entries.iter().map(|e| e.track.id).collect();
        (ids(player.model.manual()), ids(player.model.context()))
    })
}

pub(super) fn current_id(player: &Entity<Player>, cx: &mut TestAppContext) -> Option<u64> {
    player.read_with(cx, |player, _| player.current_track().map(|track| track.id))
}

#[gpui_kit::test]
fn queued_tracks_stay_behind_the_pages_that_are_still_loading(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2], cx);

    player.update(cx, |player, cx| {
        player.add_to_queue(make_tracks(&[90]), cx);
        player.insert_next(make_tracks(&[80]), cx);
        player.extend_source("playlist", "source", &make_tracks(&[1, 2, 3, 4]), cx);
        player.extend_source("playlist", "source", &make_tracks(&[1, 2, 3]), cx);
        player.extend_source("playlist", "other", &make_tracks(&[1, 2, 3, 4, 6]), cx);
    });

    assert_eq!(list_ids(&player, cx), (vec![80, 90], vec![2, 3, 4]));
}

#[gpui_kit::test]
fn a_track_queued_into_silence_starts_playing(cx: &mut TestAppContext) {
    let player = open_player(cx);

    player.update(cx, |player, cx| player.add_to_queue(make_tracks(&[7]), cx));

    assert_eq!(current_id(&player, cx), Some(7));
}

#[gpui_kit::test]
fn a_source_changed_while_loading_neither_repeats_nor_skips_tracks(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2, 3], cx);

    player.update(cx, |player, cx| {
        player.extend_source("playlist", "source", &make_tracks(&[9, 1, 3, 4, 5]), cx);
    });

    assert_eq!(list_ids(&player, cx).1, [2, 3, 9, 4, 5]);
}

#[gpui_kit::test]
fn a_repeated_track_survives_a_source_changed_while_loading(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2], cx);

    player.update(cx, |player, cx| {
        player.extend_source("playlist", "source", &make_tracks(&[9, 1, 2, 1, 3]), cx);
    });

    assert_eq!(list_ids(&player, cx).1, [2, 9, 1, 3]);
}

#[gpui_kit::test]
fn the_player_bar_modes_change_the_queue_and_come_back_after_a_restart(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2, 3, 4], cx);

    player.update(cx, |player, cx| {
        player.toggle_shuffle(cx);
        player.cycle_repeat(cx);
    });
    wait_for_preference("playback_modes", |value| value["repeat"] == 1, cx);
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let new_player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    new_player.update(cx, |player, cx| player.restore(cx));

    new_player.read_with(cx, |player, _| {
        assert!(player.is_shuffled());
        assert_eq!(player.repeat(), super::Repeat::All);
    });
}

#[gpui_kit::test]
fn a_queue_comes_back_paused_at_its_saved_position_after_a_restart(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2, 3], cx);
    player.update(cx, |player, cx| {
        player.position_secs = 41.;
        player.add_to_queue(make_tracks(&[90]), cx);
        player.save_queue(cx).detach();
        player.save_position(cx).detach();
    });
    wait_for_save(cx);
    wait_for_preference(
        "playback_position",
        |value| value["position_secs"] == 41.0,
        cx,
    );

    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let new_player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    new_player.update(cx, |player, cx| player.restore(cx));

    assert_eq!(current_id(&new_player, cx), Some(1));
    new_player.read_with(cx, |player, _| {
        assert!(!player.is_playing());
        assert_eq!(player.position_secs(), 41.);
        assert_eq!(player.queue_len(), 4);
    });
}

pub(super) fn wait_for_save(cx: &mut TestAppContext) {
    wait_for_preference("playback_queue", |value| !value.is_null(), cx);
}

fn wait_for_preference(
    key: &str,
    is_ready: impl Fn(&serde_json::Value) -> bool,
    cx: &mut TestAppContext,
) {
    let started_at = std::time::Instant::now();
    loop {
        let value = cx.update(|cx| AppState::global(cx).collection.store().preference(key));
        if value.unwrap().is_some_and(|value| is_ready(&value)) {
            return;
        }
        assert!(started_at.elapsed().as_secs() < 10, "{key} was never saved");
        cx.run_until_parked();
        std::thread::yield_now();
    }
}

#[gpui_kit::test]
fn a_queue_saved_for_another_account_is_not_restored(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2], cx);
    player.update(cx, |player, cx| player.save_queue(cx).detach());
    wait_for_save(cx);
    cx.update(|cx| {
        let store = AppState::global(cx).collection.store();
        let account = sone_store::Account {
            user_id: 2,
            country_code: "DE".into(),
        };
        store.set_account(&account).unwrap();
    });

    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let new_player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    new_player.update(cx, |player, cx| player.restore(cx));

    assert_eq!(current_id(&new_player, cx), None);
}

#[gpui_kit::test]
fn signing_out_clears_the_queue_and_the_saved_copy(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2], cx);
    player.update(cx, |player, cx| player.save_queue(cx).detach());
    wait_for_save(cx);

    player.update(cx, |player, cx| player.sign_out(cx));

    assert_eq!(current_id(&player, cx), None);
    assert_eq!(list_ids(&player, cx), (vec![], vec![]));
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let new_player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    new_player.update(cx, |player, cx| player.restore(cx));
    assert_eq!(current_id(&new_player, cx), None);
}

fn restore_queue_for(user_id: u64, cx: &mut TestAppContext) -> Entity<Player> {
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let new_player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    new_player.update(cx, |player, cx| player.restore_queue(Some(user_id), cx));
    new_player
}

#[gpui_kit::test]
fn a_rejected_session_stops_the_play_and_keeps_the_saved_queue(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2], cx);

    player.update(cx, |player, cx| player.end_session(cx));

    assert_eq!(current_id(&player, cx), None);
    assert_eq!(list_ids(&player, cx), (vec![], vec![]));
    player.read_with(cx, |player, _| assert!(!player.is_playing()));
    wait_for_save(cx);
    let same_user = restore_queue_for(1, cx);
    assert_eq!(current_id(&same_user, cx), Some(1));
    assert_eq!(list_ids(&same_user, cx), (vec![], vec![2]));
}

#[gpui_kit::test]
fn a_rejected_session_does_not_hand_its_queue_to_another_user(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2], cx);
    player.update(cx, |player, cx| player.end_session(cx));
    wait_for_save(cx);

    let other_user = restore_queue_for(2, cx);

    assert_eq!(current_id(&other_user, cx), None);
}

#[test]
fn a_superseded_play_is_never_sent_to_the_audio_thread() {
    let queue = super::AudioCommandQueue::for_tests();
    queue.supersede(2);
    queue.play(1, "old".into(), 1., None);
    queue.play(2, "new".into(), 1., None);
    assert_eq!(
        queue.calls(),
        [AudioCall::Play {
            uri: "new".into(),
            start_secs: None
        }]
    );
}

#[gpui_kit::test]
fn a_saved_position_does_not_apply_to_another_track(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2], cx);
    player.update(cx, |player, cx| {
        player.position_secs = 30.;
        player.save_queue(cx).detach();
        player.save_position(cx).detach();
    });
    wait_for_save(cx);
    player.update(cx, |player, cx| {
        player.play_next(cx);
        player.save_queue(cx).detach();
    });
    wait_for_preference(
        "playback_queue",
        |value| value["current"]["track"]["id"] == 2,
        cx,
    );
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let new_player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    new_player.update(cx, |player, cx| player.restore(cx));

    assert_eq!(current_id(&new_player, cx), Some(2));
    new_player.read_with(cx, |player, _| assert_eq!(player.position_secs(), 0.));
}

#[gpui_kit::test]
fn pausing_and_playing_save_the_position_without_rewriting_the_queue(cx: &mut TestAppContext) {
    let player = open_player(cx);
    player.update(cx, |player, cx| {
        player.model.adopt(make_tracks(&[1]).remove(0));
        player.is_stopped = false;
        player.is_playing = true;
        player.save_queue(cx).detach();
        player.save_position(cx).detach();
    });
    wait_for_preference("playback_queue", |value| !value.is_null(), cx);
    wait_for_preference("playback_position", |value| !value.is_null(), cx);
    cx.update(|cx| {
        let store = AppState::global(cx).collection.store();
        for key in ["playback_queue", "playback_position"] {
            store
                .set_preference(key, &serde_json::json!("sentinel"))
                .unwrap();
        }
    });

    player.update(cx, |player, cx| {
        player.toggle_play(cx);
        player.toggle_play(cx);
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    wait_for_preference("playback_position", |value| value != "sentinel", cx);

    cx.update(|cx| {
        let store = AppState::global(cx).collection.store();
        let queue = store.preference("playback_queue").unwrap().unwrap();
        assert_eq!(queue, "sentinel");
    });
}

#[gpui_kit::test]
fn previous_on_a_stopped_player_goes_back_whatever_the_old_position(cx: &mut TestAppContext) {
    let player = open_player(cx);
    player.update(cx, |player, cx| {
        player.model.adopt(make_tracks(&[1]).remove(0));
        player.model.adopt(make_tracks(&[2]).remove(0));
        player.position_secs = 41.;
        player.is_stopped = true;
        player.play_previous(cx);
    });

    assert_eq!(current_id(&player, cx), Some(1));
}

#[gpui_kit::test]
fn signing_out_drops_the_queue_so_another_account_cannot_resume_it(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2], cx);

    player.update(cx, |player, cx| player.sign_out(cx));

    player.read_with(cx, |player, _| {
        assert!(player.current_track().is_none());
        assert!(player.source().is_none());
        assert_eq!(player.queue_len(), 0);
    });
}

#[gpui_kit::test]
fn a_reorder_of_the_queue_moves_the_boundary_of_the_manual_section(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2, 3], cx);
    player.update(cx, |player, cx| {
        player.add_to_queue(make_tracks(&[90, 91]), cx)
    });
    let order: Vec<u64> = player.read_with(cx, |player, _| {
        let entries = player.manual_queue().iter().chain(player.context_queue());
        entries.rev().map(|entry| entry.qid).collect()
    });

    player.update(cx, |player, cx| player.reorder_queue(&order, 1, cx));

    assert_eq!(list_ids(&player, cx), (vec![3], vec![2, 91, 90]));
}

#[gpui_kit::test]
fn the_history_shows_the_last_ten_played_tracks_in_order(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let ids: Vec<u64> = (1..=14).collect();
    play(&player, &ids, cx);
    for _ in 0..12 {
        player.update(cx, |player, cx| player.play_queue_entry(0, cx));
    }

    let history: Vec<u64> = player.read_with(cx, |player, _| {
        player
            .recent_history()
            .iter()
            .map(|track| track.id)
            .collect()
    });

    assert_eq!(history, (3..=12).collect::<Vec<u64>>());
}

#[gpui_kit::test]
fn a_played_track_goes_to_the_history_without_touching_the_queue(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2, 3], cx);

    player.update(cx, |player, cx| {
        player.play_track(make_tracks(&[40]).remove(0), cx)
    });

    assert_eq!(current_id(&player, cx), Some(40));
    assert_eq!(list_ids(&player, cx), (vec![], vec![2, 3]));
    player.read_with(cx, |player, _| {
        assert_eq!(player.recent_history()[0].id, 1);
    });
}

#[gpui_kit::test]
fn clearing_the_queue_keeps_the_current_track_and_forgets_the_source(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2, 3], cx);

    player.update(cx, |player, cx| player.clear_queue(cx));

    assert_eq!(current_id(&player, cx), Some(1));
    assert_eq!(list_ids(&player, cx), (vec![], vec![]));
    player.read_with(cx, |player, _| assert!(player.source().is_none()));
}

#[gpui_kit::test]
fn a_queue_that_ended_is_saved_at_the_start_of_its_last_track(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1], cx);
    player.update(cx, |player, cx| {
        player.position_secs = 41.;
        player.save_position(cx).detach();
    });
    wait_for_preference(
        "playback_position",
        |value| value["position_secs"] == 41.0,
        cx,
    );

    player.update(cx, |player, cx| {
        let options = super::model::AdvanceOptions {
            is_explicit: false,
            is_context_first: false,
        };
        player.advance(options, cx);
        player.save_position(cx).detach();
    });

    wait_for_preference(
        "playback_position",
        |value| value["position_secs"] == 0.0,
        cx,
    );
}

#[gpui_kit::test]
fn engine_events_while_stopped_are_passed_on(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let _subscriptions = cx.update(|cx| {
        let failures = events.clone();
        let endings = events.clone();
        [
            cx.subscribe(&player, move |_, event: &PipelineFailed, _| {
                failures.borrow_mut().push(event.payload.clone());
            }),
            cx.subscribe(&player, move |_, _: &PipelineFinished, _| {
                endings.borrow_mut().push("finished".to_string());
            }),
        ]
    });

    player.update(cx, |player, cx| {
        for name in ["audio-error", "track-finished"] {
            let event = AudioEvent::Pipeline {
                name: name.into(),
                payload: "{}".into(),
            };
            player.handle_audio_event(event, cx);
        }
    });

    assert_eq!(*events.borrow(), ["{}", "finished"]);
}

#[gpui_kit::test]
fn stopping_a_stopped_player_leaves_the_engine_alone(cx: &mut TestAppContext) {
    let player = open_player(cx);

    player.update(cx, |player, cx| player.stop(cx));

    let calls = cx.update(|cx| AppState::global(cx).audio_commands.calls());
    assert!(!calls.contains(&AudioCall::Stop), "{calls:?}");
}

#[gpui_kit::test]
fn only_a_user_start_is_reported_as_requested(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let count = std::rc::Rc::new(std::cell::Cell::new(0));
    let _subscription = cx.update(|cx| {
        let count = count.clone();
        cx.subscribe(&player, move |_, _: &PlaybackRequested, _| {
            count.set(count.get() + 1)
        })
    });

    play(&player, &[1, 2], cx);
    assert_eq!(count.get(), 1);
    player.update(cx, |player, cx| {
        player.force_position(10., true, cx);
        let event = AudioEvent::Pipeline {
            name: "track-finished".into(),
            payload: "null".into(),
        };
        player.handle_audio_event(event, cx);
    });

    assert_eq!(
        player.read_with(cx, |player, _| player.current_track().map(|track| track.id)),
        Some(2)
    );
    assert_eq!(count.get(), 1);
}
