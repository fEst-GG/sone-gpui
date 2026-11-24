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

fn stored_ids(fixture: &Fixture) -> Vec<String> {
    let rows = fixture.collection.store().favorites(KIND).unwrap();
    rows.into_iter().map(|row| row.id).collect()
}

#[tokio::test]
async fn signing_out_empties_the_store_and_the_session() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().like("tracks", 7);
    fixture.sync().await;
    assert_eq!(stored_ids(&fixture), ["7"]);

    fixture.collection.sign_out().await.unwrap();

    assert!(stored_ids(&fixture).is_empty());
    assert_eq!(fixture.collection.store().account().unwrap(), None);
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
    let sync = tokio::spawn({
        let collection = fixture.collection.clone();
        async move { collection.sync(SyncMode::Delta, SyncScope::All).await }
    });
    fixture
        .server
        .wait_for_request("GET", "favorites/tracks")
        .await;
    let sign_out = tokio::spawn({
        let collection = fixture.collection.clone();
        async move { collection.sign_out().await }
    });
    while fixture.collection.client.tokens().is_some() {
        tokio::task::yield_now().await;
    }
    tokio::task::yield_now().await;
    assert!(!sign_out.is_finished());
    held_reply.release();

    assert!(sync.await.unwrap().is_err());
    sign_out.await.unwrap().unwrap();

    assert!(stored_ids(&fixture).is_empty());
    assert_eq!(fixture.collection.store().account().unwrap(), None);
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

    assert!(stored_ids(&fixture).is_empty());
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

    assert_eq!(stored_ids(&fixture), ["7"]);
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

    assert_eq!(stored_ids(&fixture), ["8"]);
}
