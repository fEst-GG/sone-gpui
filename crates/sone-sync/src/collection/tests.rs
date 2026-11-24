use sone_core::now_secs;
use sone_store::Account;
use tidal_client::tidal_api::{AuthTokens, FavoriteKind};

use crate::test_support::Fixture;
use crate::{CollectionEvent, SyncMode, SyncScope};

const KIND: FavoriteKind = FavoriteKind::Track;

fn sign_in_as(fixture: &Fixture, user_id: u64) {
    fixture.collection.client.set_tokens(Some(AuthTokens {
        access_token: "token-1".into(),
        refresh_token: "refresh".into(),
        expires_in: 3600,
        token_type: "Bearer".into(),
        user_id: Some(user_id),
        issued_at_secs: Some(now_secs()),
    }));
}

fn make_account(fixture: &Fixture) -> Account {
    Account {
        user_id: 1,
        country_code: fixture.collection.client.country_code(),
    }
}

fn read_stored_ids(fixture: &Fixture) -> Vec<String> {
    let rows = fixture.collection.store().favorites(KIND).unwrap();
    rows.into_iter().map(|row| row.id).collect()
}

#[tokio::test]
async fn signing_out_empties_the_library_and_the_session_but_keeps_the_account() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    fixture.sync().await;
    assert_eq!(read_stored_ids(&fixture), ["7"]);

    fixture.collection.sign_out().await.unwrap();

    assert!(read_stored_ids(&fixture).is_empty());
    assert_eq!(
        fixture.collection.store().account().unwrap(),
        Some(make_account(&fixture))
    );
    assert!(fixture.collection.client.tokens().is_none());
    assert!(fixture
        .drain_events()
        .contains(&CollectionEvent::AccountChanged));
}

#[tokio::test]
async fn a_sync_running_during_sign_out_writes_nothing() {
    let fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    let held_reply = fixture.server.hold_next("GET", "favorites/tracks");
    let sync_task = tokio::spawn({
        let collection = fixture.collection.clone();
        async move { collection.sync(SyncMode::Delta, SyncScope::All).await }
    });
    fixture
        .server
        .wait_for_request("GET", "favorites/tracks")
        .await;
    let sign_out_task = tokio::spawn({
        let collection = fixture.collection.clone();
        async move { collection.sign_out().await }
    });
    while fixture.collection.client.tokens().is_some() {
        tokio::task::yield_now().await;
    }
    tokio::task::yield_now().await;
    assert!(!sign_out_task.is_finished());
    held_reply.release();

    assert!(sync_task.await.unwrap().is_err());
    sign_out_task.await.unwrap().unwrap();

    assert!(read_stored_ids(&fixture).is_empty());
    assert_eq!(
        fixture.collection.store().account().unwrap(),
        Some(make_account(&fixture))
    );
}

#[tokio::test]
async fn a_rejected_unlike_in_flight_during_sign_out_does_not_restore_the_row() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    fixture.sync().await;
    fixture.server.fail_next(
        "DELETE",
        "favorites/tracks",
        fake_tidal::Fault::Status(500, String::new()),
    );
    let held_reply = fixture.server.hold_next("DELETE", "favorites/tracks");
    let edit = tokio::spawn({
        let collection = fixture.collection.clone();
        async move { collection.set_favorite(KIND, "7", None, false).await }
    });
    fixture
        .server
        .wait_for_request("DELETE", "favorites/tracks")
        .await;

    fixture.collection.sign_out().await.unwrap();
    held_reply.release();
    assert!(edit.await.unwrap().is_err());

    assert!(read_stored_ids(&fixture).is_empty());
}

#[tokio::test]
async fn signing_in_as_the_same_user_syncs_the_library_again() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    fixture.sync().await;
    fixture.collection.sign_out().await.unwrap();

    sign_in_as(&fixture, 1);
    fixture.drain_events();
    fixture.sync().await;

    assert_eq!(read_stored_ids(&fixture), ["7"]);
    assert_eq!(
        fixture.collection.store().account().unwrap(),
        Some(Account {
            user_id: 1,
            country_code: fixture.collection.client.country_code(),
        })
    );
}

#[tokio::test]
async fn signing_in_as_another_user_shows_only_that_users_library() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    fixture.sync().await;
    fixture.collection.sign_out().await.unwrap();

    sign_in_as(&fixture, 2);
    fixture.server.state().user_id = 2;
    fixture.server.state().unlike("tracks", 7);
    fixture.server.state().like("tracks", 8);
    fixture.sync().await;

    assert_eq!(read_stored_ids(&fixture), ["8"]);
}

#[tokio::test]
async fn a_favorite_planned_before_sign_out_is_dropped_after_signing_in_again() {
    let mut fixture = Fixture::start().await;
    let change = fixture.collection.plan_favorite(KIND, "7", None, true);
    fixture.collection.sign_out().await.unwrap();
    sign_in_as(&fixture, 1);
    fixture.drain_events();

    fixture.collection.apply_favorite(change).await.unwrap();

    assert!(read_stored_ids(&fixture).is_empty());
    assert!(fixture.drain_events().is_empty());
    assert!(!fixture.server.state().is_liked("tracks", 7));
}

#[tokio::test]
async fn an_edit_that_began_before_sign_out_cannot_write_after_it() {
    let mut fixture = Fixture::start().await;
    fixture.collection.sign_out().await.unwrap();
    fixture.drain_events();
    let ticket = fixture.collection.pending_edits.reserve_ticket();

    let result =
        fixture
            .collection
            .begin_favorite_edit(1, &(KIND, "7".to_string()), ticket, None, true);

    assert!(result.is_err());
    assert!(read_stored_ids(&fixture).is_empty());
    assert!(fixture.drain_events().is_empty());
}
