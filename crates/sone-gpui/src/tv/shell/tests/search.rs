use std::time::Duration;

use gpui_kit::{Entity, KeyDownEvent, Keystroke, TestAppContext, VisualTestContext};
use serde_json::json;

use super::{open_tv, press, read_focus, serve_album_tracks, wait_for};
use crate::collection::test_support::wait_until;
use crate::navigation::AppView;
use crate::tv::search::TvSearch;
use crate::tv::TvShell;

fn serve_results(server: &fake_tidal::FakeTidal) {
    let results = json!({
        "albums": { "items": [{ "id": 1, "title": "Discovery" }] },
        "artists": { "items": [{ "id": 5, "name": "Daft Punk" }] },
    });
    server.state().pages.insert("/v2/search".into(), results);
}

fn read_query(shell: &Entity<TvShell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |shell, cx| {
        let screen = shell.stack.last().unwrap().screen.clone();
        let search = screen.downcast::<TvSearch>().unwrap();
        search.read(cx).query().to_string()
    })
}

fn open_search(cx: &mut TestAppContext) -> (Entity<TvShell>, &mut VisualTestContext) {
    let (shell, _, cx) = open_tv(cx, vec![]);
    press(cx, "left down down down down enter");
    wait_for(cx, "tv-key-a");
    (shell, cx)
}

#[gpui_kit::test]
fn the_on_screen_keys_type_a_query_whose_results_open(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    serve_results(&server);
    let (shell, cx) = open_search(cx);
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-key-a"));

    press(cx, "right right right enter left left left enter");
    assert_eq!(read_query(&shell, cx), "da");
    cx.executor().advance_clock(Duration::from_millis(500));
    wait_for(cx, "tv-search-1-0");
    press(cx, &["down"; 7].join(" "));
    press(cx, "enter");

    wait_for(cx, "tv-track-2");
}

#[gpui_kit::test]
fn typing_and_backspace_edit_the_query_until_back_leaves(cx: &mut TestAppContext) {
    let (shell, cx) = open_search(cx);

    press(cx, "d->d a->a f->f t->t");
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke {
            key: "space".into(),
            key_char: Some(" ".into()),
            ..Default::default()
        },
        is_held: false,
        prefer_character_input: false,
    });
    assert_eq!(read_query(&shell, cx), "daft ");
    press(cx, "backspace backspace");
    assert_eq!(read_query(&shell, cx), "daf");
    press(cx, "backspace backspace backspace");
    assert_eq!(read_query(&shell, cx), "");
    assert!(cx.debug_bounds("tv-search").is_some());
    press(cx, "backspace");

    assert!(cx.debug_bounds("tv-search").is_none());
}

#[gpui_kit::test]
fn a_query_without_results_says_so(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    server.state().pages.insert("/v2/search".into(), json!({}));
    let (_, cx) = open_search(cx);

    press(cx, "z->z");
    cx.executor().advance_clock(Duration::from_millis(500));

    wait_for(cx, "tv-empty");
}

fn count_searches(server: &fake_tidal::FakeTidal) -> usize {
    server.requests_to("GET", "search").len()
}

#[gpui_kit::test]
fn a_failed_search_offers_a_retry(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    serve_results(&server);
    server.fail_next("GET", "search", fake_tidal::Fault::Status(500, "{}".into()));
    let (shell, cx) = open_search(cx);
    press(cx, "d->d");
    cx.executor().advance_clock(Duration::from_millis(500));
    wait_for(cx, "tv-retry");

    shell.update(cx, |shell, _| shell.ring.focus(Some("tv-retry".into())));
    press(cx, "enter");

    wait_for(cx, "tv-search-1-0");
}

#[gpui_kit::test]
fn blank_or_unchanged_queries_send_no_request(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    serve_results(&server);
    let (shell, cx) = open_search(cx);
    shell.update(cx, |shell, _| shell.ring.focus(Some("tv-key-space".into())));
    press(cx, "enter");
    cx.executor().advance_clock(Duration::from_millis(500));
    assert_eq!(count_searches(&server), 0);

    press(cx, "d->d");
    cx.executor().advance_clock(Duration::from_millis(500));
    wait_for(cx, "tv-search-1-0");
    press(cx, "enter");
    cx.executor().advance_clock(Duration::from_millis(500));
    press(cx, "x->x");
    cx.executor().advance_clock(Duration::from_millis(500));
    wait_until(cx, |_| {
        let queries: Vec<String> = server
            .requests_to("GET", "search")
            .iter()
            .map(|request| request.query("query").to_string())
            .collect();
        queries.iter().any(|query| query == "d x")
    });

    assert_eq!(count_searches(&server), 2);
}

#[gpui_kit::test]
fn focus_on_old_results_moves_to_the_new_ones(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    serve_results(&server);
    let (shell, cx) = open_search(cx);
    press(cx, "d->d");
    cx.executor().advance_clock(Duration::from_millis(500));
    wait_for(cx, "tv-search-1-0");

    press(cx, "a->a");
    shell.update(cx, |shell, _| {
        shell.ring.focus(Some("tv-search-1-0".into()))
    });
    cx.executor().advance_clock(Duration::from_millis(500));
    wait_until(cx, |cx| {
        read_focus(&shell, cx).as_deref() == Some("tv-search-0-0")
    });
    assert_eq!(count_searches(&server), 2);
}

#[gpui_kit::test]
fn a_search_view_with_a_query_searches_it(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    serve_results(&server);
    let (shell, _, cx) = open_tv(cx, vec![]);
    let view = AppView::Search {
        query: "daft".into(),
        tab: None,
    };

    shell.update(cx, |shell, cx| shell.open(view, cx));
    press(cx, "");

    assert_eq!(read_query(&shell, cx), "daft");
    wait_for(cx, "tv-search-1-0");
    press(cx, "left");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-rail-search"));
}

#[gpui_kit::test]
fn search_opened_from_the_rail_shows_its_focus_ring_without_a_key_press(cx: &mut TestAppContext) {
    let (shell, _, cx) = open_tv(cx, vec![]);
    press(cx, "left down down down down");

    cx.simulate_keystrokes("enter");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-key-a"));
    assert!(cx.debug_bounds("tv-focus-ring").is_some());
}
