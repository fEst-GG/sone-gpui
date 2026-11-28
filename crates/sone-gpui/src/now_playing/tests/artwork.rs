use gpui_kit::TestAppContext;

use super::open_drawer;
use crate::artwork::pipeline_tests::{cut_connection, download_playlist, forget_images};
use crate::artwork::{to_tidal_image_url, ArtworkCache};
use crate::collection::test_support::wait_until;
use crate::now_playing::test_support::open_layout_on;

#[gpui_kit::test]
fn the_drawer_covers_of_a_downloaded_playlist_load_without_a_connection(cx: &mut TestAppContext) {
    let server = download_playlist(cx);
    forget_images(cx);
    cut_connection(cx);
    let request_count = server.requests_to("GET", "/images/").len();
    let tracks = [1, 2]
        .iter()
        .map(|id| {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "title": format!("Song {id}"),
                "duration": 180,
                "artist": { "id": 1, "name": "Artist" },
                "album": { "id": 101, "title": "Album", "cover": "cv-101" },
            }))
            .unwrap()
        })
        .collect();
    let (fixture, cx) = open_layout_on(cx, server, tracks);
    open_drawer(cx);
    let cover = to_tidal_image_url("cv-101", 640).unwrap();
    let row_cover = to_tidal_image_url("cv-101", 80).unwrap();

    wait_until(cx, |cx| {
        [&cover, &row_cover]
            .iter()
            .all(|url| cx.update(|_, cx| cx.global::<ArtworkCache>().has_ready(url)))
    });

    assert_eq!(
        fixture.server.requests_to("GET", "/images/").len(),
        request_count
    );
}
