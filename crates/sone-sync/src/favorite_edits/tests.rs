use fake_tidal::Fault;
use serde_json::json;
use sone_core::ErrorKind;
use sone_store::{Favorite, ItemChanges};
use tidal_client::tidal_api::FavoriteKind;

use crate::test_support::Fixture;
use crate::{CollectionChanged, CollectionEvent, CollectionKind, SyncScope, SyncTrigger};

const KIND: FavoriteKind = FavoriteKind::Track;

fn is_stored(fixture: &Fixture, id: &str) -> bool {
    fixture
        .collection
        .store()
        .favorite_ids(KIND)
        .unwrap()
        .contains(id)
}

fn make_change(added_ids: &[&str], removed_ids: &[&str]) -> CollectionEvent {
    let to_strings = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    CollectionEvent::Changed(CollectionChanged {
        kind: CollectionKind::Favorites(KIND),
        changes: ItemChanges {
            added_ids: to_strings(added_ids),
            removed_ids: to_strings(removed_ids),
            ..ItemChanges::default()
        },
    })
}

#[tokio::test]
async fn a_like_is_stored_before_the_server_answers() {
    let mut fixture = Fixture::start().await;
    let held_reply = fixture.server.hold_next("POST", "favorites/tracks");
    let edit = tokio::spawn({
        let collection = fixture.collection.clone();
        async move {
            collection
                .set_favorite(KIND, "7", Some(json!({ "id": 7 })), true)
                .await
        }
    });
    fixture
        .server
        .wait_for_request("POST", "favorites/tracks")
        .await;

    assert!(is_stored(&fixture, "7"));
    assert_eq!(fixture.drain_events(), vec![make_change(&["7"], &[])]);

    held_reply.release();
    edit.await.unwrap().unwrap();
    assert!(fixture.server.state().is_liked("tracks", 7));
}

#[tokio::test]
async fn a_rejected_like_is_rolled_back() {
    let mut fixture = Fixture::start().await;
    fixture
        .server
        .fail_next("POST", "favorites/tracks", Fault::Status(500, "{}".into()));

    let error = fixture
        .collection
        .set_favorite(KIND, "7", None, true)
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Server);
    assert!(!is_stored(&fixture, "7"));
    assert_eq!(
        fixture.drain_events(),
        vec![make_change(&["7"], &[]), make_change(&[], &["7"])]
    );
}

#[tokio::test]
async fn a_rejected_unlike_restores_the_whole_row() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    fixture.sync().await;
    let stored_row = fixture.collection.store().find_favorite(KIND, "7").unwrap();
    fixture.server.fail_next(
        "DELETE",
        "favorites/tracks",
        Fault::Status(404, "{}".into()),
    );

    fixture
        .collection
        .set_favorite(KIND, "7", None, false)
        .await
        .unwrap_err();

    assert_eq!(
        fixture.collection.store().find_favorite(KIND, "7").unwrap(),
        stored_row
    );
}

#[tokio::test]
async fn a_lost_answer_is_settled_by_the_next_sync() {
    for (fault, is_liked) in [
        (Fault::DropAfterApply, true),
        (Fault::DropBeforeApply, false),
    ] {
        let mut fixture = Fixture::start().await;
        fixture.sync().await;
        fixture.server.fail_next("POST", "favorites/tracks", fault);

        let error = fixture
            .collection
            .set_favorite(KIND, "7", None, true)
            .await
            .unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Interrupted);
        assert!(is_stored(&fixture, "7"));
        fixture.sync().await;
        assert_eq!(is_stored(&fixture, "7"), is_liked);
    }
}

#[tokio::test]
async fn a_sync_started_before_a_like_does_not_undo_it() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 1);
    let held_reply = fixture.server.hold_next("GET", "favorites/tracks");
    let sync = tokio::spawn({
        let collection = fixture.collection.clone();
        async move {
            collection
                .sync(crate::SyncMode::Delta, SyncScope::Favorites)
                .await
        }
    });
    fixture
        .server
        .wait_for_request("GET", "favorites/tracks")
        .await;

    fixture
        .collection
        .set_favorite(KIND, "7", None, true)
        .await
        .unwrap();
    fixture
        .collection
        .set_favorite(KIND, "1", None, false)
        .await
        .unwrap();
    held_reply.release();
    sync.await.unwrap().unwrap();

    assert!(is_stored(&fixture, "7"));
    assert!(!is_stored(&fixture, "1"));
    fixture.sync().await;
    assert!(is_stored(&fixture, "7"));
    assert!(!is_stored(&fixture, "1"));
}

#[tokio::test]
async fn a_sync_during_a_like_does_not_undo_it() {
    let mut fixture = Fixture::start().await;
    let held_reply = fixture.server.hold_next("POST", "favorites/tracks");
    let edit = tokio::spawn({
        let collection = fixture.collection.clone();
        async move { collection.set_favorite(KIND, "7", None, true).await }
    });
    fixture
        .server
        .wait_for_request("POST", "favorites/tracks")
        .await;

    fixture.sync().await;

    assert!(is_stored(&fixture, "7"));
    held_reply.release();
    edit.await.unwrap().unwrap();
    fixture.sync().await;
    assert!(is_stored(&fixture, "7"));
}

#[tokio::test]
async fn quick_toggles_reach_the_server_in_order() {
    let fixture = Fixture::start().await;
    let held_reply = fixture.server.hold_next("POST", "favorites/tracks");
    let mut edits = tokio::task::JoinSet::new();
    let spawn_edit = |edits: &mut tokio::task::JoinSet<_>, is_favorite| {
        let collection = fixture.collection.clone();
        edits.spawn(async move { collection.set_favorite(KIND, "7", None, is_favorite).await });
    };
    spawn_edit(&mut edits, true);
    fixture
        .server
        .wait_for_request("POST", "favorites/tracks")
        .await;
    spawn_edit(&mut edits, false);
    tokio::task::yield_now().await;
    spawn_edit(&mut edits, true);
    tokio::task::yield_now().await;
    spawn_edit(&mut edits, false);
    tokio::task::yield_now().await;

    held_reply.release();
    while let Some(result) = edits.join_next().await {
        result.unwrap().unwrap();
    }

    assert!(!fixture.server.state().is_liked("tracks", 7));
    assert!(!is_stored(&fixture, "7"));
    assert_eq!(fixture.server.requests_to("DELETE", "favorites").len(), 1);
}

#[tokio::test]
async fn an_edit_during_a_sync_is_checked_again_by_the_next_one() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    fixture.sync().await;
    fixture.server.state().like("albums", 1);
    let held_reply = fixture.server.hold_next("GET", "favorites/albums");
    let sync = tokio::spawn({
        let collection = fixture.collection.clone();
        async move {
            collection
                .sync(crate::SyncMode::Delta, SyncScope::Favorites)
                .await
        }
    });
    fixture
        .server
        .wait_for_request("GET", "favorites/albums")
        .await;
    fixture
        .server
        .fail_next("DELETE", "favorites/tracks", Fault::DropBeforeApply);
    fixture
        .collection
        .set_favorite(KIND, "7", None, false)
        .await
        .unwrap_err();
    held_reply.release();
    sync.await.unwrap().unwrap();

    fixture.sync().await;

    assert!(is_stored(&fixture, "7"));
}

#[tokio::test]
async fn a_track_liked_without_its_details_gets_them_from_the_next_sync() {
    let mut fixture = Fixture::start().await;
    fixture
        .collection
        .set_favorite(KIND, "7", None, true)
        .await
        .unwrap();

    fixture.sync().await;

    let favorite = fixture.collection.store().find_favorite(KIND, "7").unwrap();
    assert_eq!(favorite.unwrap().item["id"], 7);
}

#[tokio::test]
async fn the_last_planned_change_wins_whatever_order_they_run_in() {
    let mut fixture = Fixture::start().await;
    fixture.sync().await;
    let like = fixture.collection.plan_favorite(KIND, "7", None, true);
    let unlike = fixture.collection.plan_favorite(KIND, "7", None, false);

    fixture.collection.apply_favorite(unlike).await.unwrap();
    fixture.collection.apply_favorite(like).await.unwrap();

    assert!(!is_stored(&fixture, "7"));
    assert!(!fixture.server.state().is_liked("tracks", 7));
}

#[tokio::test]
async fn a_playlist_of_someone_else_is_reconciled_with_the_library() {
    let mut fixture = Fixture::start().await;
    fixture
        .collection
        .set_favorite(FavoriteKind::Playlist, "p", None, true)
        .await
        .unwrap();

    let mut triggers = fixture.scheduler.take_triggers();
    assert_eq!(
        triggers.pop(),
        Some(SyncTrigger::EditSettled(SyncScope::All))
    );
    fixture
        .collection
        .set_favorite(KIND, "7", None, true)
        .await
        .unwrap();
    assert_eq!(
        fixture.scheduler.take_triggers(),
        [SyncTrigger::EditSettled(SyncScope::Favorites)]
    );
}

#[tokio::test]
async fn a_like_fills_in_a_blank_stored_row() {
    let fixture = Fixture::start().await;
    fixture
        .collection
        .store()
        .upsert_favorites(
            KIND,
            &[Favorite {
                id: "7".into(),
                added_at: "2026-01-01T00:00:00.000+0000".into(),
                item: serde_json::Value::Null,
            }],
        )
        .unwrap();

    fixture
        .collection
        .set_favorite(KIND, "7", Some(json!({ "id": 7, "title": "Song" })), true)
        .await
        .unwrap();

    let row = fixture
        .collection
        .store()
        .find_favorite(KIND, "7")
        .unwrap()
        .unwrap();
    assert_eq!(row.item, json!({ "id": 7, "title": "Song" }));
    assert_eq!(row.added_at, "2026-01-01T00:00:00.000+0000");
}

#[tokio::test]
async fn an_edit_in_flight_at_sign_out_leaves_no_pending_slot() {
    let mut fixture = Fixture::start().await;
    let held_reply = fixture.server.hold_next("POST", "favorites/tracks");
    let edit = tokio::spawn({
        let collection = fixture.collection.clone();
        async move { collection.set_favorite(KIND, "7", None, true).await }
    });
    fixture
        .server
        .wait_for_request("POST", "favorites/tracks")
        .await;

    fixture.collection.sign_out().await.unwrap();
    fixture.scheduler.take_triggers();
    let marker = fixture.collection.pending_edits.marker();
    assert!(!fixture.collection.pending_edits.has_favorite_edits(marker));

    held_reply.release();
    let _ = edit.await.unwrap();
    assert!(!fixture.collection.pending_edits.has_favorite_edits(marker));
    assert!(fixture.scheduler.take_triggers().is_empty());
}
