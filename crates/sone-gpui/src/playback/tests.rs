use gpui_kit::{AppContext, Entity, TestAppContext};
use tidal_client::tidal_api::TidalTrack;

use super::{PlaybackSource, Player};
use crate::collection::test_support::open_library;

fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    ids.iter()
        .map(|id| {
            serde_json::from_value(serde_json::json!({ "id": id, "title": "Song", "duration": 1 }))
                .unwrap()
        })
        .collect()
}

fn open_player(cx: &mut TestAppContext) -> Entity<Player> {
    open_library(cx, |_| {});
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx))
}

fn play(player: &Entity<Player>, ids: &[u64], index: usize, cx: &mut TestAppContext) {
    let source = PlaybackSource {
        id: "source".into(),
        name: "Source".into(),
    };
    player.update(cx, |player, cx| {
        player.play_queue(make_tracks(ids), index, source, cx)
    });
}

fn list_ids(player: &Entity<Player>, cx: &mut TestAppContext) -> Vec<u64> {
    player.read_with(cx, |player, _| player.queue.iter().map(|t| t.id).collect())
}

#[gpui_kit::test]
fn queued_tracks_stay_behind_the_pages_that_are_still_loading(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2], 0, cx);

    player.update(cx, |player, cx| {
        player.add_to_queue(make_tracks(&[90]), cx);
        player.insert_next(make_tracks(&[80]), cx);
        player.extend_source("source", &make_tracks(&[1, 2, 3, 4]));
        player.extend_source("source", &make_tracks(&[1, 2, 3]));
        player.extend_source("other", &make_tracks(&[1, 2, 3, 4, 6]));
    });

    assert_eq!(list_ids(&player, cx), [1, 80, 2, 3, 4, 90]);
}

#[gpui_kit::test]
fn a_track_inserted_behind_the_last_queued_one_stays_last(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1], 0, cx);

    player.update(cx, |player, cx| {
        player.add_to_queue(make_tracks(&[90]), cx);
        player.play_index(1, cx);
        player.insert_next(make_tracks(&[80]), cx);
        player.extend_source("source", &make_tracks(&[1, 2]));
    });

    assert_eq!(list_ids(&player, cx), [1, 2, 90, 80]);
    player.read_with(cx, |player, _| {
        assert_eq!(player.current_track().map(|track| track.id), Some(90));
    });
}

#[gpui_kit::test]
fn a_track_queued_into_silence_starts_playing(cx: &mut TestAppContext) {
    let player = open_player(cx);

    player.update(cx, |player, cx| player.add_to_queue(make_tracks(&[7]), cx));

    player.read_with(cx, |player, _| {
        assert_eq!(player.current_track().map(|track| track.id), Some(7));
    });
}

#[gpui_kit::test]
fn a_source_changed_while_loading_neither_repeats_nor_skips_tracks(cx: &mut TestAppContext) {
    let player = open_player(cx);
    play(&player, &[1, 2, 3], 0, cx);

    player.update(cx, |player, _| {
        player.extend_source("source", &make_tracks(&[9, 1, 3, 4, 5]));
    });

    assert_eq!(list_ids(&player, cx), [1, 2, 3, 9, 4, 5]);
}

#[gpui_kit::test]
fn clearing_the_player_drops_the_queue_so_another_account_cannot_resume_it(
    cx: &mut TestAppContext,
) {
    let player = open_player(cx);
    play(&player, &[1, 2], 0, cx);

    player.update(cx, |player, cx| player.clear(cx));

    player.read_with(cx, |player, _| {
        assert!(player.current_track().is_none());
        assert!(player.source().is_none());
        assert!(player.queue.is_empty());
    });
}
