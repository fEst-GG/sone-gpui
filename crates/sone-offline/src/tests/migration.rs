use sone_store::{OfflineCollection, OfflineState};

use super::fixture::Fixture;
use crate::prepare_directory;

#[tokio::test]
async fn downloads_moved_to_a_new_directory_are_still_found() {
    let mut fixture = Fixture::start().await;
    fixture.server.state().add_playlist("p", "Road", &[1]);
    fixture
        .enable(OfflineCollection::Playlist("p".into()))
        .await;
    fixture.wait_for(1, OfflineState::Ready).await;
    fixture
        .wait_until(|fixture| {
            let covers = fixture.collection.store().offline_cover_files().unwrap();
            covers.len() == 5 && fixture.list_cover_gaps().0.is_empty()
        })
        .await;
    fixture.stop_queue().await;
    let audio = fixture.read(1).unwrap();
    let track = fixture.collection.store().offline_track(1).unwrap();
    let cover_ids: Vec<_> = fixture.collection.store().offline_cover_files().unwrap();
    let requests = fixture.media_requests(1).len();

    let old = fixture.options.directory.clone();
    let new = old.parent().unwrap().join("data").join("offline");
    assert_eq!(prepare_directory(&old, &new), new);
    fixture.options.directory = new.clone();
    fixture.restart().await;
    fixture.sync().await;
    fixture.stop_queue().await;

    assert!(!old.exists());
    assert_eq!(fixture.read(1).unwrap(), audio);
    assert_eq!(fixture.collection.store().offline_track(1).unwrap(), track);
    assert_eq!(
        fixture.collection.store().offline_cover_files().unwrap(),
        cover_ids
    );
    assert_eq!(fixture.list_cover_files().len(), 5);
    assert_eq!(fixture.media_requests(1).len(), requests);
}
