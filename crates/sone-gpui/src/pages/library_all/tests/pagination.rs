use fake_tidal::Fault;
use gpui_kit::TestAppContext;
use serde_json::json;

use super::{album_page, open_view};
use crate::collection::test_support::{connect_library, wait_until};
use crate::navigation::LibraryFilter;

#[gpui_kit::test]
fn a_page_short_of_its_window_is_followed_by_the_next_window(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (view, cx) = open_view(cx, LibraryFilter::Albums);
    wait_until(cx, |cx| view.read_with(cx, |view, _| view.is_complete));
    for id in 0..120 {
        server.state().like("albums", id);
    }
    server.clear_requests();

    view.update(cx, |view, cx| {
        view.is_complete = false;
        view.apply(0, Ok(album_page(0..40, 120)), cx)
    });

    wait_until(cx, |cx| view.read_with(cx, |view, _| view.is_complete));
    assert_eq!(server.requested_offsets("/favorites/albums"), ["50", "100"]);
}

#[gpui_kit::test]
fn an_empty_window_in_the_middle_does_not_end_a_library_page(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (view, cx) = open_view(cx, LibraryFilter::Albums);
    wait_until(cx, |cx| view.read_with(cx, |view, _| view.is_complete));
    for id in 0..120 {
        server.state().like("albums", id);
    }
    server.clear_requests();
    let empty_page = json!({ "items": [], "totalNumberOfItems": 120 });
    server.fail_next(
        "GET",
        "/favorites/albums",
        Fault::Status(200, empty_page.to_string()),
    );

    view.update(cx, |view, cx| {
        view.is_complete = false;
        view.apply(0, Ok(album_page(0..50, 120)), cx)
    });

    wait_until(cx, |cx| view.read_with(cx, |view, _| view.is_complete));
    assert_eq!(server.requested_offsets("/favorites/albums"), ["50", "100"]);
    view.read_with(cx, |view, _| assert_eq!(view.items.len(), 70));
}

#[gpui_kit::test]
fn a_playlist_page_whose_cursor_comes_back_unchanged_is_the_last(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[]);
    let (view, cx) = open_view(cx, LibraryFilter::Playlists);
    wait_until(cx, |cx| view.read_with(cx, |view, _| view.is_complete));
    server.clear_requests();
    let page = |cursor: &str| {
        json!({
            "items": [{
                "itemType": "PLAYLIST",
                "trn": "trn:playlist:p",
                "name": "Road",
                "addedAt": "2026-01-01T00:00:00.000+0000",
                "lastModifiedAt": "2026-01-01T00:00:00.000+0000",
                "data": { "uuid": "p", "title": "Road" },
            }],
            "cursor": cursor,
        })
    };
    server.fail_next(
        "GET",
        "/my-collection/playlists/folders",
        Fault::Status(200, page("2").to_string()),
    );

    view.update(cx, |view, cx| {
        view.is_complete = false;
        view.apply(0, Ok(page("2")), cx)
    });

    wait_until(cx, |cx| view.read_with(cx, |view, _| view.is_complete));
    cx.run_until_parked();
    let requests = server.requests_to("GET", "/my-collection/playlists/folders");
    assert_eq!(requests.len(), 1);
}
