use gpui_kit::{
    point, px, AppContext, Entity, Modifiers, ScrollHandle, TestAppContext, VisualTestContext,
};
use serde_json::json;

use super::{Feed, Home, HomeFeedCache};
use crate::collection::test_support::{connect_library, wait_until, PLAYBACK_MANIFEST_QUERY};
use crate::pages::grid_section::{GridKind, GridSection, GridSpec};
use crate::pages::loading::LoadState;
use crate::pages::test_support::{
    assert_error_centered, click, collect_views, open_page, open_player, read_bounds,
    store_loved_tracks,
};
use crate::pages::PageScroll;
use crate::playback::Player;

fn open_home(
    cx: &mut TestAppContext,
    player: Entity<Player>,
) -> (Entity<Home>, &mut VisualTestContext) {
    open_home_with(
        cx,
        player,
        vec![json!({ "uuid": "p", "type": "PLAYLIST", "title": "Road" })],
    )
}

fn open_home_with(
    cx: &mut TestAppContext,
    player: Entity<Player>,
    items: Vec<serde_json::Value>,
) -> (Entity<Home>, &mut VisualTestContext) {
    let section = json!({ "sectionType": "SHORTCUT_LIST", "items": items });
    cx.update(|cx| {
        let mut cache = HomeFeedCache::default();
        cache.feeds.insert(
            "static".into(),
            Feed {
                sections: vec![section.to_string().into()],
                ..Default::default()
            },
        );
        cx.set_global(cache);
    });
    let home = cx.new(|cx| Home::new(player, PageScroll(ScrollHandle::new()), cx));
    let cx = open_page(cx, home.clone().into());
    (home, cx)
}

fn read_playback(
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
) -> (Option<u64>, Option<(String, String)>) {
    player.read_with(cx, |player, _| {
        let source = player
            .source()
            .map(|source| (source.kind.clone(), source.id.clone()));
        (player.model().current_track().map(|track| track.id), source)
    })
}

#[gpui_kit::test]
fn a_click_on_a_shortcut_cover_plays_it_without_opening_it(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[1, 2, 3]);
    let _held_stream = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);
    let player = open_player(cx);
    let (home, cx) = open_home(cx, player.clone());
    let views = collect_views(&home, cx);

    click(cx, "shortcut-cover-0");
    wait_until(cx, |cx| read_playback(&player, cx).0.is_some());

    assert_eq!(
        read_playback(&player, cx),
        (Some(1), Some(("playlist".into(), "p".into())))
    );
    assert!(views.borrow().is_empty());
}

#[gpui_kit::test]
fn a_click_on_a_shortcut_title_opens_it_without_playing(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let (home, cx) = open_home(cx, player.clone());
    let views = collect_views(&home, cx);
    let cover = read_bounds(cx, "shortcut-cover-0");

    cx.simulate_click(
        cover.center() + point(cover.size.width, px(0.)),
        Modifiers::default(),
    );

    assert_eq!(views.borrow().len(), 1);
    assert_eq!(read_playback(&player, cx), (None, None));
}

#[gpui_kit::test]
fn a_link_shortcut_opens_in_the_browser_and_has_nothing_to_play(cx: &mut TestAppContext) {
    let rewind = json!({
        "_itemType": "DEEP_LINK",
        "id": "rewind_url",
        "title": "Rewind 2026",
        "url": "https://rewind.tidal.com/2026/abc",
    });
    let task = json!({
        "_itemType": "TASK",
        "title": "Transfer your music",
        "actions": [{ "url": "https://api.tidal.com/v2/onboarding/tmm/migration" }],
    });
    let player = open_player(cx);
    let (home, cx) = open_home_with(cx, player.clone(), vec![rewind, task]);
    let views = collect_views(&home, cx);

    assert!(cx.debug_bounds("shortcut-cover-0-play").is_none());
    let cover = read_bounds(cx, "shortcut-cover-0");
    cx.simulate_click(
        cover.center() + point(cover.size.width, px(0.)),
        Modifiers::default(),
    );
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://rewind.tidal.com/2026/abc")
    );
    let cover = read_bounds(cx, "shortcut-cover-1");
    cx.simulate_click(
        cover.center() + point(cover.size.width, px(0.)),
        Modifiers::default(),
    );
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://offer.tidal.com/playlist/migration/26180fa2974a442282303354c30853f3")
    );
    assert!(views.borrow().is_empty());
    assert_eq!(read_playback(&player, cx), (None, None));
}

#[gpui_kit::test]
fn a_click_on_the_loved_tracks_cover_plays_the_loved_tracks(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    store_loved_tracks(cx, &server);
    let _held_stream = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);
    let player = open_player(cx);
    let (home, cx) = open_home(cx, player.clone());
    let views = collect_views(&home, cx);

    click(cx, "shortcut-cover-loved");
    wait_until(cx, |cx| read_playback(&player, cx).0.is_some());

    assert_eq!(
        read_playback(&player, cx),
        (Some(2), Some(("favorites".into(), "favorites".into())))
    );
    assert_eq!(player.read_with(cx, |player, _| player.queue_len()), 2);
    assert!(views.borrow().is_empty());
}

#[gpui_kit::test]
fn a_click_on_the_loved_tracks_cover_of_a_recent_grid_plays_the_loved_tracks(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    store_loved_tracks(cx, &server);
    let _held_stream = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);
    let player = open_player(cx);
    let spec = GridSpec {
        title: "Recently played".into(),
        section_type: None,
        items: vec![json!({ "id": "tidal://my-collection/tracks", "title": "My Tracks" })],
        view_all: None,
        kind: GridKind::Compact,
    };
    let grid = cx.new(|_| GridSection::new("grid", spec, player.clone()));
    let cx = open_page(cx, grid.clone().into());
    let views = collect_views(&grid, cx);

    click(cx, "grid-item-0-cover");
    wait_until(cx, |cx| read_playback(&player, cx).0.is_some());

    assert_eq!(
        read_playback(&player, cx),
        (Some(2), Some(("favorites".into(), "favorites".into())))
    );
    assert!(views.borrow().is_empty());
}

#[gpui_kit::test]
fn a_failed_home_centers_its_error_below_the_tabs(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let player = open_player(cx);
    cx.update(|cx| cx.set_global(HomeFeedCache::default()));
    let home = cx.new(|cx| Home::new(player, PageScroll(ScrollHandle::new()), cx));
    let cx = open_page(cx, home.clone().into());
    home.update(cx, |home, cx| {
        home.state = LoadState::Failed("offline".to_string().into());
        cx.notify();
    });

    assert_error_centered(cx, "home-retry");
}
