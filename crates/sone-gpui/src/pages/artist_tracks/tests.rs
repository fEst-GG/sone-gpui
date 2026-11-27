use gpui_kit::{px, AppContext, ScrollHandle, TestAppContext};
use serde_json::json;

use super::{parse_page_tracks, ArtistTracksView};
use crate::pages::loading::LoadState;
use crate::pages::test_support::{open_page, open_player, read_bounds};
use crate::pages::PageScroll;

mod sticky;

fn open_tracks(
    cx: &mut TestAppContext,
) -> (
    gpui_kit::Entity<ArtistTracksView>,
    &mut gpui_kit::VisualTestContext,
) {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        ArtistTracksView::new(
            5,
            "Daft Punk".into(),
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    (view, cx)
}

#[gpui_kit::test]
fn the_skeleton_keeps_the_gap_the_title_leaves_before_the_rows(cx: &mut TestAppContext) {
    let (view, cx) = open_tracks(cx);
    view.update(cx, |view, cx| {
        view.state = LoadState::Loading;
        cx.notify();
    });

    let title = read_bounds(cx, "skeleton-tracks-title");
    let first_row = read_bounds(cx, "skeleton-tracks-row-0");

    assert_eq!(first_row.origin.y - title.origin.y, px(72.));
}

#[gpui_kit::test]
fn an_artist_without_tracks_gets_a_titled_empty_state(cx: &mut TestAppContext) {
    let (view, cx) = open_tracks(cx);
    view.update(cx, |view, cx| view.apply(0, Ok(json!({ "items": [] })), cx));

    assert_eq!(read_bounds(cx, "artist-tracks-empty").size.height, px(184.));
}

#[test]
fn page_rows_become_tracks_with_a_main_artist_backfilled() {
    let raw = json!({ "items": [
        { "data": { "id": 1, "title": "A", "duration": 10, "artists": [{ "id": 5, "name": "X" }] } },
        { "id": 2, "title": "B", "duration": 20 },
        { "data": { "nonsense": true } }
    ]});
    let tracks = parse_page_tracks(&raw);
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].artist.as_ref().map(|artist| artist.id), Some(5));
}
