use super::tests::{
    advance_to, current_id, ids, is_reachable, make_playing_model, make_source, make_tracks,
    FakeRandom,
};
use super::*;

fn follow(model: &mut QueueModel, order: &[u64]) {
    model.follow_source_order("playlist", "p", &make_tracks(order));
}

#[test]
fn the_rest_of_the_source_follows_a_new_order_and_the_current_track_stays() {
    let mut model = make_playing_model(&[1, 2, 3, 4]);

    follow(&mut model, &[4, 3, 2, 1]);

    assert_eq!(current_id(&model), Some(1));
    assert_eq!(ids(model.context()), [4, 3, 2]);
    assert_eq!(ids(&model.source().unwrap().tracks), [4, 3, 2, 1]);
}

#[test]
fn manual_entries_and_autoplay_tracks_keep_their_place() {
    let mut model = make_playing_model(&[1, 2, 3, 4]);
    model.add_to_queue(make_tracks(&[90]), None);
    model.play_next_in_queue(make_tracks(&[80]), None, None);
    model.append_to_context(make_tracks(&[70]), &mut FakeRandom);
    model.autoplay_ids.insert(70);

    follow(&mut model, &[4, 3, 2, 1]);

    assert_eq!(ids(model.manual()), [80, 90]);
    assert_eq!(ids(model.context()), [4, 3, 2, 70]);
}

#[test]
fn a_queue_from_another_source_is_left_alone() {
    let mut model = make_playing_model(&[1, 2, 3]);

    model.follow_source_order("playlist", "other", &make_tracks(&[3, 2, 1]));
    model.follow_source_order("favorites", "p", &make_tracks(&[3, 2, 1]));

    assert_eq!(ids(model.context()), [2, 3]);
}

#[test]
fn tracks_missing_from_the_order_keep_their_slots() {
    let mut model = make_playing_model(&[1, 2, 3, 4]);

    follow(&mut model, &[3, 2]);

    assert_eq!(ids(model.context()), [3, 2, 4]);
}

#[test]
fn a_queue_playing_a_manual_entry_still_follows_the_stashed_source() {
    let mut model = make_playing_model(&[1, 2, 3]);
    model.add_to_queue(make_tracks(&[90]), Some(make_source("q")));
    advance_to(&mut model, AdvanceOptions::default());
    assert_eq!(current_id(&model), Some(90));

    follow(&mut model, &[3, 2, 1]);

    assert_eq!(ids(model.context()), [3, 2]);
    assert_eq!(ids(&model.context_source().unwrap().tracks), [3, 2, 1]);
}

#[test]
fn a_shuffled_queue_keeps_its_order_and_unshuffles_into_the_new_one() {
    let mut model = make_playing_model(&[1, 2, 3, 4]);
    model.toggle_shuffle(&mut FakeRandom);
    let shuffled_ids = ids(model.context());
    assert_ne!(shuffled_ids, [2, 3, 4]);

    follow(&mut model, &[4, 3, 2, 1]);
    assert_eq!(ids(model.context()), shuffled_ids);

    model.toggle_shuffle(&mut FakeRandom);
    assert_eq!(ids(model.context()), [4, 3, 2]);
}

#[test]
fn stepping_back_after_a_sort_keeps_the_new_source_order() {
    let mut model = make_playing_model(&[1, 2, 3, 4]);
    advance_to(&mut model, AdvanceOptions::default());

    follow(&mut model, &[4, 3, 2, 1]);
    model.step_back(&is_reachable);

    assert_eq!(current_id(&model), Some(1));
    assert_eq!(ids(&model.source().unwrap().tracks), [4, 3, 2, 1]);
}

#[test]
fn a_rollback_after_a_sort_keeps_the_new_source_order() {
    let mut model = make_playing_model(&[1, 2, 3, 4]);
    advance_to(&mut model, AdvanceOptions::default());

    follow(&mut model, &[4, 3, 2, 1]);
    model.roll_back_play();

    assert_eq!(current_id(&model), Some(1));
    assert_eq!(ids(&model.source().unwrap().tracks), [4, 3, 2, 1]);
}
