use serde_json::json;
use tidal_client::tidal_api::TidalTrack;

use super::*;

pub(super) struct FakeRandom;

impl Random for FakeRandom {
    fn next_below(&mut self, _: usize) -> usize {
        0
    }
}

pub(super) fn make_track(id: u64) -> TidalTrack {
    serde_json::from_value(json!({ "id": id, "title": "Song", "duration": 200 })).unwrap()
}

fn make_flagged_track(id: u64, extra: serde_json::Value) -> TidalTrack {
    let mut value = json!({ "id": id, "title": "Song", "duration": 200 });
    value
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(value).unwrap()
}

pub(super) fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    ids.iter().map(|id| make_track(*id)).collect()
}

pub(super) fn ids(entries: &[QueueEntry]) -> Vec<u64> {
    entries.iter().map(|entry| entry.track.id).collect()
}

pub(super) fn make_source(id: &str) -> PlaybackSource {
    PlaybackSource {
        kind: "playlist".into(),
        id: id.into(),
        name: id.into(),
    }
}

pub(super) fn is_reachable(_: &TidalTrack) -> bool {
    true
}

pub(super) fn make_playing_model(track_ids: &[u64]) -> QueueModel {
    let mut model = QueueModel::new();
    model.play_from_source(make_tracks(track_ids), 0, make_source("p"), &mut FakeRandom);
    model
}

pub(super) fn advance_to(model: &mut QueueModel, options: AdvanceOptions) -> Option<u64> {
    match model.advance(options, &is_reachable, &mut FakeRandom) {
        AdvanceResult::Play(pending) => Some(pending.entry.track.id),
        _ => None,
    }
}

pub(super) fn current_id(model: &QueueModel) -> Option<u64> {
    model.current_track().map(|track| track.id)
}

fn explicit_options() -> AdvanceOptions {
    AdvanceOptions {
        is_explicit: true,
        ..AdvanceOptions::default()
    }
}

#[test]
fn playing_from_the_middle_wraps_the_rest_around() {
    let mut model = QueueModel::new();
    model.play_from_source(
        make_tracks(&[1, 2, 3, 4]),
        2,
        make_source("p"),
        &mut FakeRandom,
    );
    assert_eq!(current_id(&model), Some(3));
    assert_eq!(ids(model.context()), [4, 1, 2]);
    assert_eq!(model.source().unwrap().tracks.len(), 4);
}

#[test]
fn the_manual_queue_drains_before_the_context() {
    let mut model = make_playing_model(&[1, 2, 3]);
    model.add_to_queue(make_tracks(&[90]), None);
    model.add_to_queue(make_tracks(&[91]), None);
    model.play_next_in_queue(make_tracks(&[80, 81]), None, None);
    let order: Vec<_> = (0..5)
        .map(|_| advance_to(&mut model, AdvanceOptions::default()))
        .collect();
    assert_eq!(order, [Some(80), Some(81), Some(90), Some(91), Some(2)]);
}

#[test]
fn a_context_first_skip_keeps_the_manual_queue_waiting() {
    let mut model = make_playing_model(&[1, 2]);
    model.add_to_queue(make_tracks(&[90]), None);
    let options = AdvanceOptions {
        is_context_first: true,
        ..AdvanceOptions::default()
    };
    assert_eq!(advance_to(&mut model, options), Some(2));
    assert_eq!(ids(model.manual()), [90]);
    assert_eq!(advance_to(&mut model, options), Some(90));
}

#[test]
fn unplayable_tracks_are_skipped_and_only_unavailable_ones_are_reported() {
    let mut model = QueueModel::new();
    model.set_content_prefs(ContentPrefs {
        allow_explicit: false,
        allow_ai: true,
    });
    let list = vec![
        make_track(1),
        make_flagged_track(2, json!({ "itemType": "video" })),
        make_flagged_track(3, json!({ "explicit": true })),
        make_flagged_track(4, json!({ "allowStreaming": false })),
        make_flagged_track(
            5,
            json!({ "streamStartDate": "2999-01-01T00:00:00.000+0000" }),
        ),
        make_track(6),
    ];
    model.replace_context(list, ContextOptions::default());
    assert_eq!(advance_to(&mut model, AdvanceOptions::default()), Some(1));
    match model.advance(AdvanceOptions::default(), &is_reachable, &mut FakeRandom) {
        AdvanceResult::Play(pending) => {
            assert_eq!(pending.entry.track.id, 6);
            assert!(pending.has_skipped);
        }
        other => panic!("{other:?}"),
    }
    assert!(model.context().is_empty());
}

#[test]
fn a_track_that_is_not_reachable_offline_is_skipped() {
    let mut model = make_playing_model(&[1, 2, 3]);
    let only_three = |track: &TidalTrack| track.id == 3;
    match model.advance(AdvanceOptions::default(), &only_three, &mut FakeRandom) {
        AdvanceResult::Play(pending) => assert_eq!(pending.entry.track.id, 3),
        other => panic!("{other:?}"),
    }
}

#[test]
fn repeat_one_replays_unless_the_skip_is_explicit() {
    let mut model = make_playing_model(&[1, 2]);
    model.set_repeat(Repeat::One);
    assert!(matches!(
        model.advance(AdvanceOptions::default(), &is_reachable, &mut FakeRandom),
        AdvanceResult::RepeatCurrent
    ));
    assert_eq!(advance_to(&mut model, explicit_options()), Some(2));
}

#[test]
fn repeat_all_rebuilds_from_the_source_and_keeps_history() {
    let mut model = make_playing_model(&[1, 2]);
    model.set_repeat(Repeat::All);
    assert_eq!(advance_to(&mut model, AdvanceOptions::default()), Some(2));
    assert_eq!(advance_to(&mut model, AdvanceOptions::default()), Some(1));
    assert_eq!(ids(model.context()), [2]);
    assert_eq!(model.history().len(), 2);
}

#[test]
fn repeat_all_without_a_source_loops_history_and_clears_it() {
    let mut model = QueueModel::new();
    let entry = model.stamp(make_track(1));
    model.commit_play(entry, true);
    let entry = model.stamp(make_track(2));
    model.commit_play(entry, true);
    model.set_repeat(Repeat::All);
    assert_eq!(advance_to(&mut model, AdvanceOptions::default()), Some(1));
    assert_eq!(ids(model.context()), [2]);
    assert!(model.history().is_empty());
}

#[test]
fn an_exhausted_queue_asks_for_radio_only_with_autoplay_and_a_track_mix() {
    let mut model = QueueModel::new();
    let entry = model.stamp(make_flagged_track(
        1,
        json!({ "mixes": { "TRACK_MIX": "mix1" } }),
    ));
    model.commit_play(entry, true);
    assert!(matches!(
        model.advance(AdvanceOptions::default(), &is_reachable, &mut FakeRandom),
        AdvanceResult::Ended
    ));
    model.set_autoplay(true);
    assert!(matches!(
        model.advance(AdvanceOptions::default(), &is_reachable, &mut FakeRandom),
        AdvanceResult::NeedsRadio
    ));
    assert_eq!(model.track_mix_id().as_deref(), Some("mix1"));
}

#[test]
fn radio_skips_played_tracks_and_queues_the_rest() {
    let mut model = make_playing_model(&[1]);
    let pending = model.begin_radio(make_tracks(&[1, 7, 8])).unwrap();
    assert_eq!(pending.entry.track.id, 7);
    assert_eq!(ids(model.context()), [8]);
    assert!(model.uses_track_gain());
    assert_eq!(advance_to(&mut model, AdvanceOptions::default()), Some(8));
}

#[test]
fn previous_returns_to_history_and_requeues_the_current_track_first() {
    let mut model = make_playing_model(&[1, 2, 3]);
    advance_to(&mut model, AdvanceOptions::default());
    match model.step_back(&is_reachable) {
        StepBackResult::Play(pending) => assert_eq!(pending.entry.track.id, 1),
        other => panic!("{other:?}"),
    }
    assert_eq!(ids(model.manual()), [2]);
    assert_eq!(advance_to(&mut model, AdvanceOptions::default()), Some(2));
    assert_eq!(advance_to(&mut model, AdvanceOptions::default()), Some(3));
}

#[test]
fn previous_without_history_walks_the_source_and_otherwise_restarts() {
    let mut model = QueueModel::new();
    model.play_from_source(
        make_tracks(&[1, 2, 3]),
        1,
        make_source("p"),
        &mut FakeRandom,
    );
    match model.step_back(&is_reachable) {
        StepBackResult::Play(pending) => assert_eq!(pending.entry.track.id, 1),
        other => panic!("{other:?}"),
    }
    assert_eq!(ids(model.context()), [2, 3, 1]);
    assert!(matches!(
        model.step_back(&is_reachable),
        StepBackResult::Restart
    ));
}

#[test]
fn shuffle_reorders_the_queue_and_unshuffle_restores_what_is_left() {
    let mut model = make_playing_model(&[1, 2, 3, 4, 5]);
    model.toggle_shuffle(&mut FakeRandom);
    assert_ne!(ids(model.context()), [2, 3, 4, 5]);
    advance_to(&mut model, AdvanceOptions::default());
    model.toggle_shuffle(&mut FakeRandom);
    let mut remaining_ids = ids(model.context());
    assert_eq!(remaining_ids.len(), 3);
    let sorted_ids = remaining_ids.clone();
    remaining_ids.sort();
    assert_eq!(sorted_ids, remaining_ids);
    assert!(!model.is_shuffled());
}

#[test]
fn removing_by_combined_index_hits_the_manual_queue_first() {
    let mut model = make_playing_model(&[1, 2, 3]);
    model.add_to_queue(make_tracks(&[90, 91]), None);
    model.remove_at(1);
    model.remove_at(2);
    assert_eq!(ids(model.manual()), [90]);
    assert_eq!(ids(model.context()), [2]);
}

#[test]
fn a_duplicate_track_is_a_separate_queue_entry() {
    let mut model = QueueModel::new();
    model.replace_context(make_tracks(&[5, 5, 5]), ContextOptions::default());
    model.toggle_shuffle(&mut FakeRandom);
    model.remove_at(0);
    model.toggle_shuffle(&mut FakeRandom);
    assert_eq!(ids(model.context()), [5, 5]);
}

#[test]
fn reordering_splits_the_manual_part_from_the_context() {
    let mut model = make_playing_model(&[1, 2, 3]);
    model.add_to_queue(make_tracks(&[90]), None);
    let qids: Vec<u64> = model
        .manual()
        .iter()
        .chain(model.context())
        .map(|entry| entry.qid)
        .collect();
    model.reorder(&[qids[2], qids[0], qids[1]], 2);
    assert_eq!(ids(model.manual()), [3, 90]);
    assert_eq!(ids(model.context()), [2]);
}

#[test]
fn clearing_keeps_the_playing_track_and_drops_everything_else() {
    let mut model = make_playing_model(&[1, 2, 3]);
    model.add_to_queue(make_tracks(&[90]), None);
    model.clear_queue();
    assert!(model.manual().is_empty() && model.context().is_empty());
    assert!(model.source().is_none());
    assert_eq!(current_id(&model), Some(1));
}

#[test]
fn a_loading_playlist_appends_only_the_tracks_not_queued_yet() {
    let mut model = make_playing_model(&[1, 2]);
    model.extend_source(
        "playlist",
        "p",
        &make_tracks(&[1, 2, 3, 4]),
        &mut FakeRandom,
    );
    model.extend_source("playlist", "p", &make_tracks(&[1, 2, 3]), &mut FakeRandom);
    model.extend_source(
        "playlist",
        "other",
        &make_tracks(&[1, 2, 3, 4, 6]),
        &mut FakeRandom,
    );
    model.extend_source(
        "playlist-recs",
        "p",
        &make_tracks(&[1, 2, 3, 4, 7]),
        &mut FakeRandom,
    );
    assert_eq!(ids(model.context()), [2, 3, 4]);
    assert_eq!(model.source().unwrap().tracks.len(), 4);
}

#[test]
fn appending_while_shuffled_never_goes_in_front_of_the_head() {
    let mut model = make_playing_model(&[1, 2, 3]);
    model.toggle_shuffle(&mut FakeRandom);
    let head = ids(model.context())[0];
    model.append_to_context(make_tracks(&[7, 8]), &mut FakeRandom);
    assert_eq!(ids(model.context())[0], head);
    assert_eq!(model.context().len(), 4);
}

#[test]
fn a_gapless_advance_removes_exactly_the_armed_instance() {
    let mut model = make_playing_model(&[1, 2, 2]);
    let armed_track = model.predict_next(&is_reachable).unwrap().qid;
    let second_qid = model.context()[1].qid;
    assert_ne!(armed_track, second_qid);
    model.advance_gapless(second_qid, 2).unwrap();
    assert_eq!(model.context()[0].qid, armed_track);
    assert_eq!(model.context().len(), 1);
    assert_eq!(model.history().len(), 1);
}

#[test]
fn gapless_prediction_follows_the_next_track_and_stands_down_when_it_cannot() {
    let mut model = make_playing_model(&[1, 2]);
    assert_eq!(model.predict_next(&is_reachable).unwrap().track.id, 2);
    model.add_to_queue(make_tracks(&[9]), Some(make_source("other")));
    assert!(model.predict_next(&is_reachable).is_none());
    model.remove_at(0);
    model.set_repeat(Repeat::One);
    assert!(model.predict_next(&is_reachable).is_none());
    model.set_repeat(Repeat::Off);
    assert!(model.predict_next(&|_: &TidalTrack| false).is_none());
}

#[test]
fn a_tagged_manual_track_shows_its_own_source_and_hands_it_back() {
    let mut model = make_playing_model(&[1, 2]);
    model.add_to_queue(make_tracks(&[9]), Some(make_source("album")));
    assert_eq!(advance_to(&mut model, AdvanceOptions::default()), Some(9));
    assert_eq!(model.source().unwrap().source.id, "album");
    assert_eq!(model.context_source().unwrap().source.id, "p");
    assert_eq!(advance_to(&mut model, AdvanceOptions::default()), Some(2));
    assert_eq!(model.source().unwrap().source.id, "p");
    assert!(model.context_source().is_none());
}

#[test]
fn the_third_failure_in_a_row_stops_the_skipping() {
    let mut model = make_playing_model(&[1, 2, 3]);
    assert!(!model.record_failure());
    assert!(!model.record_failure());
    assert!(model.record_failure());
    assert!(!model.record_failure());
    assert!(!model.record_failure());
    advance_to(&mut model, explicit_options());
    assert!(!model.record_failure());
    assert!(!model.record_failure());
    assert!(model.record_failure());
}

#[test]
fn playing_all_keeps_the_manual_queue_only_for_artists() {
    let mut model = make_playing_model(&[1]);
    model.add_to_queue(make_tracks(&[90]), None);
    model.play_all(
        make_tracks(&[5, 6]),
        make_source("p2"),
        false,
        &mut FakeRandom,
    );
    assert!(model.manual().is_empty());
    model.add_to_queue(make_tracks(&[90]), None);
    let artist = PlaybackSource {
        kind: "artist".into(),
        ..make_source("a")
    };
    model.play_all(make_tracks(&[5, 6]), artist, false, &mut FakeRandom);
    assert_eq!(ids(model.manual()), [90]);
}

#[test]
fn a_snapshot_restores_the_queue_without_reusing_instance_ids() {
    let mut model = make_playing_model(&[1, 2, 3]);
    advance_to(&mut model, AdvanceOptions::default());
    model.add_to_queue(make_tracks(&[90]), None);
    let json = serde_json::to_string(&model.snapshot(7)).unwrap();

    let snapshot: QueueSnapshot = serde_json::from_str(&json).unwrap();
    assert_eq!(snapshot.user_id, 7);
    let mut restored = QueueModel::new();
    restored.restore(snapshot);
    assert_eq!(current_id(&restored), current_id(&model));
    assert_eq!(ids(restored.context()), ids(model.context()));
    assert_eq!(ids(restored.manual()), [90]);
    assert_eq!(restored.history().len(), 1);
    let new_entry = restored.stamp(make_track(1));
    assert!(model
        .context()
        .iter()
        .all(|entry| entry.qid < new_entry.qid));
}

#[test]
fn a_snapshot_restores_without_the_blocked_tracks_including_the_current_one() {
    let mut model = QueueModel::new();
    let list = vec![
        make_flagged_track(1, json!({ "explicit": true })),
        make_track(2),
        make_flagged_track(3, json!({ "ai": true })),
        make_track(4),
    ];
    model.play_all(list, make_source("a"), false, &mut FakeRandom);
    model.add_to_queue(
        vec![make_flagged_track(90, json!({ "explicit": true }))],
        None,
    );
    let snapshot = model.snapshot(7);

    let mut restored = QueueModel::new();
    restored.set_content_prefs(ContentPrefs {
        allow_explicit: false,
        allow_ai: false,
    });
    restored.restore(snapshot);

    assert_eq!(current_id(&restored), None);
    assert_eq!(ids(restored.context()), [2, 4]);
    assert!(restored.manual().is_empty());
}

#[test]
fn a_blocked_track_names_the_setting_that_blocks_it() {
    let prefs = ContentPrefs {
        allow_explicit: false,
        allow_ai: false,
    };
    let explicit = make_flagged_track(1, json!({ "explicit": true }));
    let both = make_flagged_track(2, json!({ "explicit": true, "ai": true }));

    assert_eq!(prefs.block_reason(&explicit), Some(BlockReason::Explicit));
    assert_eq!(prefs.block_reason(&both), Some(BlockReason::Ai));
    assert_eq!(prefs.block_reason(&make_track(3)), None);
    assert_eq!(
        BlockReason::Explicit.message(),
        "Explicit content is turned off in Settings"
    );
    assert_eq!(
        BlockReason::Ai.message(),
        "AI content is turned off in Settings"
    );
}

#[test]
fn a_snapshot_with_a_broken_entry_keeps_the_rest() {
    let json = json!({
        "user_id": 1,
        "context": [{ "qid": 1, "track": { "id": 4, "title": "T", "duration": 1 } }, { "qid": 2 }],
    });
    let snapshot: QueueSnapshot = serde_json::from_value(json).unwrap();
    assert_eq!(snapshot.context.len(), 1);
}

fn is_chosen_after_advance(model: &mut QueueModel, options: AdvanceOptions) -> bool {
    match model.advance(options, &is_reachable, &mut FakeRandom) {
        AdvanceResult::Play(pending) => pending.is_chosen_by_user,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_manual_track_is_chosen_only_by_an_explicit_advance() {
    let mut model = make_playing_model(&[1]);
    model.add_to_queue(make_tracks(&[2, 3]), None);

    assert!(!is_chosen_after_advance(
        &mut model,
        AdvanceOptions::default()
    ));
    assert!(is_chosen_after_advance(&mut model, explicit_options()));
}

#[test]
fn a_context_track_is_chosen_unless_the_radio_queued_it() {
    let mut model = make_playing_model(&[1, 2]);
    assert!(is_chosen_after_advance(
        &mut model,
        AdvanceOptions::default()
    ));
    let pending = model.begin_radio(make_tracks(&[7, 8, 9])).unwrap();
    assert!(!pending.is_chosen_by_user);

    assert!(!is_chosen_after_advance(
        &mut model,
        AdvanceOptions::default()
    ));
    model.replace_context(make_tracks(&[8]), ContextOptions::default());
    assert!(is_chosen_after_advance(
        &mut model,
        AdvanceOptions::default()
    ));
}

#[test]
fn a_track_picked_in_the_queue_or_stepped_back_to_is_chosen() {
    let mut model = make_playing_model(&[1, 2, 3]);
    model.begin_radio(make_tracks(&[7, 8, 9])).unwrap();

    assert!(model.play_at(1).unwrap().is_chosen_by_user);
    match model.step_back(&is_reachable) {
        StepBackResult::Play(pending) => assert!(pending.is_chosen_by_user),
        other => panic!("{other:?}"),
    }
}
