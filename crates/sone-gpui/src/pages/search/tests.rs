use gpui_kit::AppContext;
use serde_json::json;

use super::{has_any_results, SearchView};
use crate::navigation::SearchTab;
use crate::pages::loading::LoadState;
use crate::pages::test_support::{
    click, hover, is_shown, open_page, open_player, read_bounds, right_click,
};
use crate::pages::PageScroll;

mod sticky;

#[test]
fn a_response_with_only_empty_lists_has_no_results() {
    let empty = json!({ "tracks": [], "albums": [], "artists": [], "playlists": [], "videos": [] });
    assert!(!has_any_results(&empty));
    let with_video = json!({ "tracks": [], "videos": [{ "id": 1 }] });
    assert!(has_any_results(&with_video));
}

fn open_top_hits(cx: &mut gpui_kit::TestAppContext) -> &mut gpui_kit::VisualTestContext {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        SearchView::new(
            "daft".into(),
            Some(SearchTab::TopHits),
            player,
            PageScroll(gpui_kit::ScrollHandle::new()),
            cx,
        )
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while view.read_with(cx, |view, _| matches!(view.state, LoadState::Loading))
        && std::time::Instant::now() < deadline
    {
        cx.run_until_parked();
        std::thread::yield_now();
    }
    let results = json!({
        "tracks": [],
        "albums": [{ "id": 2, "title": "Discovery" }],
        "topHits": [
            { "hitType": "ARTISTS", "id": 1, "name": "Daft Punk" },
            { "hitType": "ALBUMS", "id": 2, "title": "Discovery", "artistName": "Daft Punk" }
        ]
    });
    view.update(cx, |view, cx| view.apply(Ok(results), cx));
    open_page(cx, view.into())
}

#[gpui_kit::test]
fn a_right_click_on_a_top_hit_opens_its_context_menu(cx: &mut gpui_kit::TestAppContext) {
    let cx = open_top_hits(cx);
    let hit = read_bounds(cx, "top-hit-1");

    right_click(cx, hit.center());

    assert!(is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn the_more_button_on_a_top_hit_opens_its_context_menu(cx: &mut gpui_kit::TestAppContext) {
    let cx = open_top_hits(cx);
    let hit = read_bounds(cx, "top-hit-1");
    hover(cx, hit.center());

    click(cx, "top-hit-more-1");

    assert!(is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn a_search_loads_behind_tabs_tracks_albums_and_artists(cx: &mut gpui_kit::TestAppContext) {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        SearchView::new(
            "daft".into(),
            None,
            player,
            PageScroll(gpui_kit::ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    view.update(cx, |view, cx| {
        view.state = LoadState::Loading;
        cx.notify();
    });

    assert!(is_shown(cx, "skeleton-search-tab-5"));
    assert!(!is_shown(cx, "skeleton-search-tab-6"));
    assert!(is_shown(cx, "skeleton-search-track-4"));
    assert!(!is_shown(cx, "skeleton-search-track-5"));
    assert!(is_shown(cx, "skeleton-search-album-5"));
    assert!(is_shown(cx, "skeleton-search-artist-5"));
    assert!(!is_shown(cx, "skeleton-search-artist-6"));
}
