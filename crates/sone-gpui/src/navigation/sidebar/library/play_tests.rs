use fake_tidal::{FakeTidal, HeldReply};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::super::tests::show_sidebar_with;
use crate::collection::test_support::{connect_library, wait_until, PLAYBACK_MANIFEST_QUERY};
use crate::navigation::sidebar::{Sidebar, SidebarMode};
use crate::pages::test_support::{click, collect_views, open_player, store_loved_tracks};
use crate::playback::Player;

fn read_source(player: &Entity<Player>, cx: &VisualTestContext) -> Option<(String, String)> {
    player.read_with(cx, |player, _| {
        let source = player.source()?;
        player.model().current_track()?;
        Some((source.kind.clone(), source.id.clone()))
    })
}

struct Fixture {
    sidebar: Entity<Sidebar>,
    player: Entity<Player>,
    _server: FakeTidal,
    _held_stream: HeldReply,
}

fn open_playing_sidebar(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p0", "A", &[1, 2, 3]);
    store_loved_tracks(cx, &server);
    let held_stream = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);
    let player = open_player(cx);
    let (sidebar, cx) = show_sidebar_with(cx, player.clone());
    let fixture = Fixture {
        sidebar,
        player,
        _server: server,
        _held_stream: held_stream,
    };
    (fixture, cx)
}

#[gpui_kit::test]
fn a_click_on_a_playlist_cover_plays_it_without_opening_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open_playing_sidebar(cx);
    let (sidebar, player) = (fixture.sidebar.clone(), fixture.player.clone());
    let views = collect_views(&sidebar, cx);

    click(cx, "sidebar-playlist-p0-cover");
    wait_until(cx, |cx| read_source(&player, cx).is_some());

    assert_eq!(
        read_source(&player, cx),
        Some(("playlist".into(), "p0".into()))
    );
    assert!(views.borrow().is_empty());
}

#[gpui_kit::test]
fn a_click_on_the_loved_tracks_cover_plays_the_loved_tracks_without_opening_them(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = open_playing_sidebar(cx);
    let (sidebar, player) = (fixture.sidebar.clone(), fixture.player.clone());
    let views = collect_views(&sidebar, cx);

    click(cx, "sidebar-loved-tracks-cover");
    wait_until(cx, |cx| read_source(&player, cx).is_some());

    assert_eq!(
        read_source(&player, cx),
        Some(("favorites".into(), "favorites".into()))
    );
    assert!(views.borrow().is_empty());
}

#[gpui_kit::test]
fn a_click_on_the_row_opens_it_without_playing(cx: &mut TestAppContext) {
    let (fixture, cx) = open_playing_sidebar(cx);
    let (sidebar, player) = (fixture.sidebar.clone(), fixture.player.clone());
    let views = collect_views(&sidebar, cx);
    let row = cx.debug_bounds("sidebar-playlist-p0").unwrap();
    let cover = cx.debug_bounds("sidebar-playlist-p0-cover").unwrap();
    let title = gpui_kit::point(row.right() - gpui_kit::px(8.), cover.center().y);

    cx.simulate_click(title, gpui_kit::Modifiers::default());

    assert_eq!(views.borrow().len(), 1);
    assert_eq!(read_source(&player, cx), None);
}

#[gpui_kit::test]
fn a_click_on_a_collapsed_row_cover_opens_it_without_playing(cx: &mut TestAppContext) {
    let (fixture, cx) = open_playing_sidebar(cx);
    let (sidebar, player) = (fixture.sidebar.clone(), fixture.player.clone());
    let views = collect_views(&sidebar, cx);
    click(cx, "library-collapse");
    cx.run_until_parked();
    let mode = sidebar.read_with(cx, |sidebar, cx| sidebar.panel().read(cx).mode());
    assert_eq!(mode, SidebarMode::Collapsed);
    assert!(cx.debug_bounds("sidebar-playlist-p0-cover-play").is_none());

    click(cx, "sidebar-playlist-p0-cover");
    cx.run_until_parked();

    assert_eq!(views.borrow().len(), 1);
    assert_eq!(read_source(&player, cx), None);
}
