use tidal_client::tidal_api::FavoriteKind;

use crate::test_support::Fixture;

async fn sync_liked_tracks(unavailable_ids: Vec<u64>, count: u64) -> (Fixture, Vec<String>) {
    let mut fixture = Fixture::start().await;
    fixture.server.state().unlisted_kind = Some("TRACK".into());
    fixture.server.state().unavailable_track_ids = unavailable_ids;
    for id in 1..=count {
        fixture.server.state().like("tracks", id);
    }
    fixture.sync().await;
    let stored_ids = fixture
        .collection
        .store()
        .favorite_ids(FavoriteKind::Track)
        .unwrap();
    let mut stored_ids: Vec<String> = stored_ids.into_iter().collect();
    stored_ids.sort_by_key(|id| id.parse::<u64>().unwrap());
    (fixture, stored_ids)
}

#[tokio::test]
async fn a_short_page_of_favorites_is_followed_by_the_next_window() {
    let (fixture, stored_ids) = sync_liked_tracks(vec![1400, 1500], 1500).await;

    let expected_ids: Vec<String> = (1..=1500)
        .filter(|id| *id != 1400 && *id != 1500)
        .map(|id| id.to_string())
        .collect();
    assert_eq!(stored_ids, expected_ids);
    assert_eq!(
        fixture.server.requested_offsets("/favorites/tracks"),
        ["0", "1000"]
    );
}

#[tokio::test]
async fn an_empty_window_in_the_middle_does_not_end_the_favorites() {
    let (fixture, stored_ids) = sync_liked_tracks((501..=1500).collect(), 2500).await;

    let expected_ids: Vec<String> = (1..=500)
        .chain(1501..=2500)
        .map(|id| id.to_string())
        .collect();
    assert_eq!(stored_ids, expected_ids);
    assert_eq!(
        fixture.server.requested_offsets("/favorites/tracks"),
        ["0", "1000", "2000"]
    );
}
