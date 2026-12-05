use gpui_kit::TestAppContext;
use serde_json::{json, Value};

use super::{
    build_albums, build_row, open_tv, open_tv_with_home, press, read_focus, serve_album_tracks,
    wait_for,
};

fn wrap_items(items: Vec<Value>) -> Vec<Value> {
    items
        .into_iter()
        .map(|item| json!({ "type": "ALBUM", "data": item }))
        .collect()
}

#[gpui_kit::test]
fn a_home_tab_shows_its_own_rows(cx: &mut TestAppContext) {
    let tabs = build_tabs();
    let (shell, _, cx) = open_tv_with_home(
        cx,
        vec![
            (
                "static",
                json!({ "tabs": tabs, "sections": [build_row("First", build_albums(1..4))] }),
            ),
            (
                "videos",
                json!({ "sections": [build_row("Clips", build_albums(4..9))] }),
            ),
        ],
    );

    press(cx, "up");
    assert_eq!(
        read_focus(&shell, cx).as_deref(),
        Some("tv-home-tab-static")
    );
    press(cx, "right enter");

    assert!(cx.debug_bounds("tv-home-0-4").is_some());
    assert_eq!(
        read_focus(&shell, cx).as_deref(),
        Some("tv-home-tab-videos")
    );
}

#[gpui_kit::test]
fn the_quick_access_grid_leads_with_loved_tracks(cx: &mut TestAppContext) {
    let shortcuts = json!({
        "sectionType": "SHORTCUT_LIST",
        "title": "",
        "items": build_albums(1..3),
    });
    let (shell, _, cx) = open_tv(cx, vec![shortcuts, build_row("First", build_albums(3..6))]);

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-quick-0"));
    assert!(cx.debug_bounds("tv-quick-2").is_some());
    assert!(cx.debug_bounds("tv-quick-3").is_none());
    press(cx, "down");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-home-0-0"));
    press(cx, "up enter");

    wait_for(cx, "tv-list-empty");
}

#[gpui_kit::test]
fn home_loads_more_rows_near_the_bottom(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    let more_page = json!({
        "items": [{ "type": "HORIZONTAL_LIST", "title": "Later", "items": wrap_items(build_albums(20..23)) }],
        "page": { "cursor": null },
    });
    server
        .state()
        .pages
        .insert("/v2/home/feed/static".into(), more_page);
    let rows: Vec<Value> = (0..8)
        .map(|index| build_row(&format!("Row {index}"), build_albums(1..4)))
        .collect();
    let page = json!({ "sections": rows, "cursor": "c1" });
    let (_, _, cx) = open_tv_with_home(cx, vec![("static", page)]);

    press(cx, &["down"; 7].join(" "));

    wait_for(cx, "tv-home-8-0");
}

#[gpui_kit::test]
fn a_long_album_loads_its_next_tracks_near_the_end(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    server.state().album_tracks.insert(1, (1..=150).collect());
    let (shell, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..2))]);
    press(cx, "enter");
    wait_for(cx, "tv-track-99");
    assert!(cx.debug_bounds("tv-track-100").is_none());

    shell.update(cx, |shell, _| shell.ring.focus(Some("tv-track-97".into())));
    press(cx, "down down");

    wait_for(cx, "tv-track-149");
}

#[gpui_kit::test]
fn explore_on_the_rail_opens_its_pages(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    let explore = json!({ "sections": [
        { "sectionType": "PAGE_LINKS_CLOUD", "title": "Genres", "items": [
            { "title": "Pop", "apiPath": "pages/genre_pop" },
        ] },
        build_row("New", build_albums(1..3)),
    ] });
    let pop = json!({ "sections": [build_row("Pop hits", build_albums(3..5))] });
    server
        .state()
        .pages
        .insert("/v1/pages/explore".into(), explore);
    server
        .state()
        .pages
        .insert("/v1/pages/genre_pop".into(), pop);
    let (shell, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);

    press(cx, "left down enter");
    wait_for(cx, "tv-page-1-1");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-page-0-0"));
    press(cx, "enter");
    wait_for(cx, "tv-page-0-1");
    press(cx, "escape");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-page-0-0"));

    press(cx, "escape");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-home-0-0"));
}

fn build_tabs() -> Value {
    json!([
        { "name": "For You", "tabType": "STATIC" },
        { "name": "Videos", "tabType": "VIDEOS" },
    ])
}

#[gpui_kit::test]
fn a_tab_left_while_loading_does_not_replace_the_tab_shown(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    let videos = json!({
        "items": [{ "type": "HORIZONTAL_LIST", "title": "Clips", "items": wrap_items(build_albums(4..9)) }],
    });
    server
        .state()
        .pages
        .insert("/v2/home/feed/videos".into(), videos);
    let held_reply = server.hold_next("GET", "home/feed/videos");
    let home =
        json!({ "tabs": build_tabs(), "sections": [build_row("First", build_albums(1..4))] });
    let (shell, _, cx) = open_tv_with_home(cx, vec![("static", home)]);

    press(cx, "up right enter left enter");
    held_reply.release();
    let explore = json!({ "sections": [build_row("New", build_albums(1..3))] });
    server
        .state()
        .pages
        .insert("/v1/pages/explore".into(), explore);
    press(cx, "left down enter");
    wait_for(cx, "tv-page-0-1");
    press(cx, "escape up");

    assert!(cx.debug_bounds("tv-home-0-2").is_some());
    assert!(cx.debug_bounds("tv-home-0-3").is_none());
    assert_eq!(
        read_focus(&shell, cx).as_deref(),
        Some("tv-home-tab-static")
    );
}

#[gpui_kit::test]
fn a_short_home_loads_its_next_rows_without_scrolling(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    let more_page = json!({
        "items": [{ "type": "HORIZONTAL_LIST", "title": "Later", "items": wrap_items(build_albums(20..23)) }],
        "page": { "cursor": null },
    });
    server
        .state()
        .pages
        .insert("/v2/home/feed/static".into(), more_page);
    let page = json!({ "sections": [build_row("Only", build_albums(1..3))], "cursor": "c1" });
    let (_, _, cx) = open_tv_with_home(cx, vec![("static", page)]);

    wait_for(cx, "tv-home-1-0");
}

#[gpui_kit::test]
fn loved_tracks_stay_reachable_without_other_shortcuts(cx: &mut TestAppContext) {
    let my_tracks = json!({ "title": "My Tracks" });
    let shortcuts = json!({ "sectionType": "SHORTCUT_LIST", "title": "", "items": [my_tracks] });
    let (shell, _, cx) = open_tv(cx, vec![shortcuts]);

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-quick-0"));
    assert!(cx.debug_bounds("tv-quick-1").is_none());
}

#[gpui_kit::test]
fn link_shortcuts_open_in_the_browser(cx: &mut TestAppContext) {
    let rewind = json!({
        "_itemType": "DEEP_LINK",
        "id": "rewind_url",
        "title": "Rewind 2026",
        "url": "https://rewind.tidal.com/2026/abc?src=app",
    });
    let task = json!({
        "_itemType": "TASK",
        "title": "Choose your favorites",
        "actions": [{ "type": "APP_NAVIGATION", "url": "tidal://pick-artists" }],
    });
    let shortcuts = json!({ "sectionType": "SHORTCUT_LIST", "title": "", "items": [rewind, task] });
    let (_, _, cx) = open_tv(cx, vec![shortcuts]);

    press(cx, "right enter");
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://rewind.tidal.com/2026/abc?src=app")
    );
    press(cx, "right enter");
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://tidal.com/pick-artists")
    );
}

#[gpui_kit::test]
fn explore_on_the_rail_again_returns_to_the_link_left(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    let explore = json!({ "sections": [
        { "sectionType": "PAGE_LINKS_CLOUD", "title": "Genres", "items": [
            { "title": "Pop", "apiPath": "pages/genre_pop" },
            { "title": "Rock", "apiPath": "pages/genre_rock" },
        ] },
    ] });
    let rock = json!({ "sections": [build_row("Rock hits", build_albums(3..5))] });
    server
        .state()
        .pages
        .insert("/v1/pages/explore".into(), explore);
    server
        .state()
        .pages
        .insert("/v1/pages/genre_rock".into(), rock);
    let (shell, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);
    press(cx, "left down enter");
    wait_for(cx, "tv-page-0-1");

    press(cx, "right enter");
    wait_for(cx, "tv-page-0-1");
    press(cx, "left");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-rail-explore"));
    press(cx, "enter");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-page-0-1"));
    assert!(cx.debug_bounds("tv-page-0-0").is_some());
}
