use std::cell::RefCell;
use std::rc::Rc;

use fake_tidal::{FakeTidal, Fault};
use gpui_kit::base::Root;
use gpui_kit::{px, size, AppContext, Entity, Modifiers, TestAppContext, VisualTestContext};

use super::tests::{redraw, Harness};
use super::PlaylistView;
use crate::collection::test_support::{connect_library, wait_until};
use crate::navigation::{AppView, PlaylistSummary, ViewSelected};
use crate::playback::Player;

fn open_unloaded<'a>(
    cx: &'a mut TestAppContext,
    server: &FakeTidal,
    is_loading_started: bool,
) -> (Entity<PlaylistView>, &'a mut VisualTestContext) {
    server.state().add_playlist("p", "Road", &[1, 2]);
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let playlist = PlaylistSummary {
        uuid: "p".into(),
        title: "Road".into(),
        ..Default::default()
    };
    let view = cx.new(|cx| {
        let mut view = PlaylistView::new(playlist, true, player, cx);
        if is_loading_started {
            view.load_tracks(cx);
        }
        view
    });
    let harness = cx.new(|_| Harness {
        playlist_view: view.clone(),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1200.), px(800.)));
    (view, cx)
}

#[gpui_kit::test]
fn a_playlist_loads_behind_the_detail_skeleton(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (_, cx) = open_unloaded(cx, &server, false);
    redraw(cx);

    assert!(cx.debug_bounds("skeleton-detail-filter").is_some());
    assert!(cx.debug_bounds("skeleton-detail-row-7").is_some());
}

#[gpui_kit::test]
fn a_failed_playlist_load_offers_a_way_back(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.fail_next("GET", "/playlists/p/items", Fault::Status(500, "{}".into()));
    let (view, cx) = open_unloaded(cx, &server, true);
    let selected_views = Rc::new(RefCell::new(Vec::new()));
    let log = selected_views.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ViewSelected(view), _| {
            log.borrow_mut().push(view.clone())
        })
    });
    wait_until(cx, |cx| view.read_with(cx, |view, _| !view.is_loading));
    redraw(cx);

    let go_back = cx.debug_bounds("go-back").expect("no way back is shown");
    cx.simulate_click(go_back.center(), Modifiers::default());

    assert_eq!(*selected_views.borrow(), [AppView::Home]);
}

#[gpui_kit::test]
fn a_missing_playlist_shows_the_not_found_page(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.fail_next("GET", "/playlists/p/items", Fault::Status(404, "{}".into()));
    let (view, cx) = open_unloaded(cx, &server, true);
    wait_until(cx, |cx| view.read_with(cx, |view, _| !view.is_loading));
    redraw(cx);

    assert!(cx.debug_bounds("go-home").is_some());
    assert!(cx.debug_bounds("go-back").is_none());
}
