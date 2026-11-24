use std::sync::Arc;

use sone_core::crypto::Crypto;
use sone_core::now_secs;
use sone_store::{OfflineCollection, OfflineState};

use super::fixture::{make_tokens, Fixture};
use crate::{OfflineError, PauseReason, OFFLINE_LIMIT_SECS};

async fn start_with_track() -> Fixture {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.wait_for(1, OfflineState::Ready).await;
    fixture
}

fn set_user(fixture: &Fixture, user_id: u64) {
    let client = fixture.collection.client();
    client.set_tokens(Some(make_tokens(user_id)));
}

#[tokio::test]
async fn a_signed_out_account_cannot_play_its_files() {
    let fixture = start_with_track().await;
    fixture.collection.client().set_tokens(None);

    assert!(matches!(fixture.read(1), Err(OfflineError::SignedOut)));
    assert!(matches!(
        fixture.offline.find(1),
        Err(OfflineError::SignedOut)
    ));

    set_user(&fixture, 1);
    assert!(fixture.read(1).is_ok());
}

#[tokio::test]
async fn another_account_neither_plays_nor_keeps_the_files() {
    let mut fixture = start_with_track().await;
    let files = fixture.list_files();
    set_user(&fixture, 2);
    assert!(matches!(fixture.read(1), Err(OfflineError::SignedOut)));
    let stored_file = std::fs::read(&files[0]).unwrap();

    fixture.server.state().user_id = 2;
    fixture.server.state().unlike("tracks", 1);
    fixture.sync().await;
    fixture
        .wait_until(|fixture| fixture.list_files().is_empty())
        .await;

    let snapshot = fixture.offline.snapshot().unwrap();
    assert!(snapshot.tracks.is_empty());
    assert!(snapshot.collections.is_empty());
    assert!(matches!(fixture.read(1), Err(OfflineError::NotDownloaded)));

    fixture.love(&[1]).await;
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.wait_for(1, OfflineState::Ready).await;
    assert!(fixture.read(1).is_ok());
    std::fs::write(&fixture.list_files()[0], stored_file).unwrap();
    assert!(matches!(fixture.read(1), Err(OfflineError::Corrupted)));
}

#[tokio::test]
async fn an_account_change_during_a_download_leaves_no_file() {
    let mut fixture = Fixture::start().await;
    fixture.love(&[1]).await;
    let held_reply = fixture.server.hold_next("GET", "/3.mp4");
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.server.wait_for_request("GET", "/3.mp4").await;
    set_user(&fixture, 2);
    fixture.sync().await;
    held_reply.release();

    fixture
        .wait_until(|fixture| fixture.list_files().is_empty())
        .await;

    assert!(fixture
        .collection
        .store()
        .offline_tracks()
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn files_play_for_thirty_days_without_a_session_check() {
    let fixture = start_with_track().await;
    let store = fixture.collection.store();
    let verify_at = |secs| store.record_verified_session(1, secs).unwrap();

    verify_at(now_secs() - OFFLINE_LIMIT_SECS + 60);
    assert!(fixture.read(1).is_ok());
    assert!(!fixture.offline.snapshot().unwrap().is_expired());

    verify_at(now_secs() - OFFLINE_LIMIT_SECS - 60);
    assert!(matches!(fixture.read(1), Err(OfflineError::Expired)));
    assert!(fixture.offline.snapshot().unwrap().is_expired());

    verify_at(now_secs() + 3 * 24 * 60 * 60);
    assert!(matches!(fixture.read(1), Err(OfflineError::Expired)));

    fixture.sync().await;
    assert!(fixture.read(1).is_ok());
}

#[tokio::test]
async fn a_damaged_file_is_refused_and_downloaded_again() {
    let mut fixture = start_with_track().await;
    let path = fixture.list_files().remove(0);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[70_000] ^= 1;
    std::fs::write(&path, bytes).unwrap();
    fixture.server.clear_requests();

    assert!(matches!(fixture.read(1), Err(OfflineError::Corrupted)));
    fixture.wait_for(1, OfflineState::Ready).await;

    assert!(fixture.read(1).is_ok());
    assert_eq!(fixture.media_requests(1).len(), 5);
    assert_eq!(fixture.list_files().len(), 1);
}

#[tokio::test]
async fn a_file_cut_short_is_refused_and_downloaded_again() {
    let mut fixture = start_with_track().await;
    let path = fixture.list_files().remove(0);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() - 100]).unwrap();

    assert!(matches!(
        fixture.offline.open(1).map(|_| ()),
        Err(OfflineError::Corrupted)
    ));
    fixture.wait_for(1, OfflineState::Ready).await;

    assert!(fixture.read(1).is_ok());
}

#[tokio::test]
async fn files_of_another_key_are_kept_until_the_downloads_are_removed() {
    let mut fixture = start_with_track().await;
    let own_key = std::mem::replace(&mut fixture.crypto, Arc::new(Crypto::for_tests()));
    fixture.restart().await;
    fixture
        .wait_until(|fixture| fixture.offline.pause_reason() == Some(PauseReason::WrongKey))
        .await;
    assert!(matches!(fixture.read(1), Err(OfflineError::WrongKey)));
    assert!(matches!(
        fixture.offline.find(1),
        Err(OfflineError::WrongKey)
    ));
    assert_eq!(fixture.list_files().len(), 1);

    let other_key = std::mem::replace(&mut fixture.crypto, own_key);
    fixture.restart().await;
    assert!(fixture.read(1).is_ok());

    fixture.crypto = other_key;
    fixture.restart().await;
    fixture.collection.disable_all_offline().unwrap();
    fixture
        .wait_until(|fixture| {
            fixture.list_files().is_empty() && fixture.offline.pause_reason().is_none()
        })
        .await;
    fixture.enable(OfflineCollection::LovedTracks).await;
    fixture.wait_for(1, OfflineState::Ready).await;
    assert!(fixture.read(1).is_ok());
}

#[tokio::test]
async fn a_file_that_cannot_be_read_for_now_is_kept() {
    let fixture = start_with_track().await;
    let path = fixture.list_files().remove(0);
    let saved_path = path.with_extension("saved");
    std::fs::rename(&path, &saved_path).unwrap();
    std::fs::create_dir(&path).unwrap();

    assert!(matches!(fixture.read(1), Err(OfflineError::Io(_))));
    assert_eq!(fixture.state(1), Some(OfflineState::Ready));

    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(&saved_path, &path).unwrap();
    assert!(fixture.read(1).is_ok());
}
