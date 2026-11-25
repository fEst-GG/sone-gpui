use rusqlite::Connection;

use super::{OfflinePlay, PlayProgress};
use crate::LibraryStore;

fn make_play(track_id: u64) -> OfflinePlay {
    OfflinePlay {
        session_id: format!("session-{track_id}"),
        track_id,
        actual_track_id: Some(track_id + 100),
        source_type: Some("ALBUM".into()),
        source_id: Some("7".into()),
        quality: "LOSSLESS".into(),
        audio_mode: "STEREO".into(),
        presentation: "FULL".into(),
        duration_secs: 180,
        started_at_secs: 1_000,
    }
}

fn make_progress(played_secs: f64) -> PlayProgress {
    PlayProgress {
        played_secs,
        end_position_secs: played_secs,
        ended_at_secs: 1_000 + played_secs as u64,
    }
}

#[test]
fn a_play_is_stored_when_it_starts_and_keeps_its_last_progress() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("library.sqlite");
    let store = LibraryStore::open(&path).unwrap();
    let id = store.begin_offline_play(&make_play(5)).unwrap();
    store.update_offline_play(id, &make_progress(42.)).unwrap();
    drop(store);

    let store = LibraryStore::open(&path).unwrap();
    let plays = store.offline_plays().unwrap();

    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0].id, id);
    assert_eq!(plays[0].play, make_play(5));
    assert_eq!(plays[0].progress, make_progress(42.));
}

#[test]
fn a_removed_play_is_gone_and_the_others_stay() {
    let store = LibraryStore::open_in_memory().unwrap();
    let first = store.begin_offline_play(&make_play(5)).unwrap();
    let second = store.begin_offline_play(&make_play(6)).unwrap();

    store.remove_offline_play(first).unwrap();

    let ids: Vec<u64> = store
        .offline_plays()
        .unwrap()
        .iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(ids, [second]);
}

#[test]
fn plays_recorded_before_the_report_columns_are_filled_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("library.sqlite");
    let mut connection = Connection::open(&path).unwrap();
    crate::schema::migrate_to(&mut connection, 2).unwrap();
    connection
        .execute_batch(
            "INSERT INTO offline_plays (track_id, source_id, quality, started_at_secs,
                ended_at_secs, end_position_secs)
             VALUES (5, 'favorites', NULL, 1, 2, 90.5);",
        )
        .unwrap();
    drop(connection);

    let store = LibraryStore::open(&path).unwrap();
    let plays = store.offline_plays().unwrap();

    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0].progress.played_secs, 90.5);
    assert_eq!(plays[0].play.source_type.as_deref(), Some("ITEM"));
    assert_eq!(plays[0].play.source_id.as_deref(), Some("5"));
    assert_eq!(plays[0].play.quality, "LOSSLESS");
    assert_eq!(plays[0].play.session_id.len(), 32);
}
