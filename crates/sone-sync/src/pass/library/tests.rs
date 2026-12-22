use fake_tidal::Fault;
use serde_json::json;

use crate::test_support::Fixture;

#[tokio::test]
async fn a_folder_page_whose_cursor_comes_back_unchanged_is_the_last() {
    let mut fixture = Fixture::start().await;
    for index in 0..120 {
        fixture
            .server
            .state()
            .add_playlist(&format!("p{index}"), &format!("{index}"), &[]);
    }
    let repeated_page = json!({
        "items": [{
            "itemType": "PLAYLIST",
            "trn": "trn:playlist:p0",
            "name": "0",
            "addedAt": "2026-01-01T00:00:00.000+0000",
            "lastModifiedAt": "2026-01-01T00:00:00.000+0000",
            "data": { "uuid": "p0", "title": "0" },
        }],
        "cursor": "50",
        "totalNumberOfItems": 120,
    });
    let fault = Fault::Status(200, repeated_page.to_string());
    fixture.server.fail_next("GET", "cursor=50", fault);

    fixture.sync().await;

    let requests = fixture.server.requests_to("GET", "/playlists/folders");
    let cursors: Vec<&str> = requests
        .iter()
        .map(|request| request.query("cursor"))
        .collect();
    assert_eq!(cursors, ["", "50"]);
}
