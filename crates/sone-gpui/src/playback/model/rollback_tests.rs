use super::tests::{
    advance_to, current_id, ids, is_reachable, make_playing_model, make_source, make_track,
    make_tracks, FakeRandom,
};
use super::*;

fn history_ids(model: &QueueModel) -> Vec<u64> {
    model
        .history()
        .iter()
        .map(|played| played.entry.track.id)
        .collect()
}

#[test]
fn a_failed_step_back_leaves_the_queue_as_it_was() {
    let mut model = make_playing_model(&[1, 2, 3]);
    advance_to(&mut model, AdvanceOptions::default());
    model.step_back(&is_reachable);

    model.roll_back_play();

    assert_eq!(current_id(&model), Some(2));
    assert_eq!(history_ids(&model), [1]);
    assert!(model.manual().is_empty());
    assert_eq!(ids(model.context()), [3]);
}

#[test]
fn a_failed_manual_entry_returns_to_the_manual_queue_and_its_source() {
    let mut model = make_playing_model(&[1, 2]);
    model.add_to_queue(make_tracks(&[90]), Some(make_source("q")));

    advance_to(&mut model, AdvanceOptions::default());
    model.roll_back_play();

    assert_eq!(current_id(&model), Some(1));
    assert_eq!(ids(model.manual()), [90]);
    assert!(ids(model.context()) == [2]);
    assert_eq!(model.source().unwrap().source.id, "p");
    assert!(model.context_source().is_none());
}

#[test]
fn a_failed_shuffled_entry_returns_to_its_place_in_the_original_order() {
    let mut model = make_playing_model(&[1, 2, 3, 4]);
    model.toggle_shuffle(&mut FakeRandom);
    let original_before = model.original.as_ref().map(|original| ids(original));
    advance_to(&mut model, AdvanceOptions::default());

    model.roll_back_play();

    assert_eq!(
        model.original.as_ref().map(|original| ids(original)),
        original_before
    );
}

#[test]
fn a_failed_repeat_one_replay_keeps_the_current_track() {
    let mut model = make_playing_model(&[1, 2]);
    advance_to(&mut model, AdvanceOptions::default());
    model.clear_checkpoint();
    model.set_repeat(Repeat::One);
    assert!(matches!(
        model.advance(AdvanceOptions::default(), &is_reachable, &mut FakeRandom),
        AdvanceResult::RepeatCurrent
    ));

    model.roll_back_play();

    assert_eq!(current_id(&model), Some(2));
    assert_eq!(history_ids(&model), [1]);
}

#[test]
fn a_rollback_restores_the_history_entry_the_commit_evicted() {
    let mut model = QueueModel::new();
    for id in 1..=MAX_HISTORY as u64 + 2 {
        let entry = model.stamp(make_track(id));
        model.commit_play(entry, true);
    }
    let history_before = history_ids(&model);
    let entry = model.stamp(make_track(9999));
    model.commit_play(entry, true);

    model.roll_back_play();

    assert_eq!(history_ids(&model), history_before);
}
