use fake_tidal::{FakeTidal, Fault};
use gpui_kit::base::Root;
use gpui_kit::{px, size, AppContext, Entity, Modifiers, TestAppContext, VisualTestContext};

use super::tests::{list_track_ids, redraw, Harness};
use super::PlaylistView;
use crate::collection::test_support::{connect_library, wait_until};
use crate::navigation::PlaylistSummary;
use crate::playback::Player;
use crate::toast::{ToastKind, Toaster};

const FIRST_ROW: &str = "track-row-1000000";

fn open<'a>(
    cx: &'a mut TestAppContext,
    server: &FakeTidal,
    is_user_playlist: bool,
) -> (Entity<PlaylistView>, &'a mut VisualTestContext) {
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let playlist = PlaylistSummary {
        uuid: "p".into(),
        title: "Road".into(),
        ..Default::default()
    };
    let view = cx.new(|cx| {
        let mut view = PlaylistView::new(playlist, is_user_playlist, player, cx);
        view.load_tracks(cx);
        view.load_recommendations(cx);
        view
    });
    let harness = cx.new(|_| Harness {
        playlist_view: view.clone(),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1200.), px(2400.)));
    let item_count = server.state().playlists["p"].items.len();
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.tracks.len() == item_count && !view.recommendations.is_loading
        })
    });
    redraw(cx);
    (view, cx)
}

fn serve(server: &FakeTidal, recommended: std::ops::Range<u64>) {
    let mut state = server.state();
    state.add_playlist("p", "Road", &[1, 2]);
    state.edit_playlist("p", |playlist| playlist.recommended = recommended.collect());
}

fn visible_ids(view: &Entity<PlaylistView>, cx: &mut VisualTestContext) -> Vec<u64> {
    view.read_with(cx, |view, _| {
        view.recommendations
            .visible()
            .iter()
            .map(|t| t.id)
            .collect()
    })
}

#[gpui_kit::test]
fn ten_recommendations_follow_the_tracks_with_a_refresh_button(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    serve(&server, 100..130);
    let (view, cx) = open(cx, &server, true);

    assert_eq!(visible_ids(&view, cx), (100..110).collect::<Vec<_>>());
    let last_track = cx.debug_bounds("track-row-1").unwrap();
    let first_recommendation = cx.debug_bounds(FIRST_ROW).unwrap();
    assert!(first_recommendation.origin.y > last_track.origin.y);
    assert!(cx.debug_bounds("track-row-1000009").is_some());
    assert!(cx.debug_bounds("track-row-1000010").is_none());
    assert!(cx.debug_bounds("recommendations-refresh").is_some());
}

#[gpui_kit::test]
fn no_recommendations_leave_no_section(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    serve(&server, 0..0);
    let (_, cx) = open(cx, &server, true);

    assert!(cx.debug_bounds(FIRST_ROW).is_none());
    assert!(cx.debug_bounds("recommendations-refresh").is_none());
}

#[gpui_kit::test]
fn a_failed_recommendation_request_leaves_no_section(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    serve(&server, 100..130);
    server.fail_next(
        "GET",
        "/playlists/p/recommendations/items",
        Fault::Status(500, "{}".into()),
    );
    let (view, cx) = open(cx, &server, true);

    assert!(visible_ids(&view, cx).is_empty());
    assert!(cx.debug_bounds(FIRST_ROW).is_none());
}

#[gpui_kit::test]
fn refresh_shows_the_next_ten_and_then_fetches_the_next_batch(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    serve(&server, 100..220);
    let (view, cx) = open(cx, &server, true);
    let refresh = |cx: &mut VisualTestContext| {
        let button = cx.debug_bounds("recommendations-refresh").unwrap();
        cx.simulate_click(button.center(), Modifiers::default());
        redraw(cx);
    };

    for start in [110, 120, 130, 140] {
        refresh(cx);
        assert_eq!(
            visible_ids(&view, cx),
            (start..start + 10).collect::<Vec<_>>()
        );
    }
    assert_eq!(
        server
            .requests_to("GET", "/playlists/p/recommendations/items")
            .len(),
        1
    );

    refresh(cx);
    wait_until(cx, |cx| visible_ids(&view, cx).first() == Some(&150));
    let requests = server.requests_to("GET", "/playlists/p/recommendations/items");
    assert_eq!(requests[1].query("offset"), "50");
}

#[gpui_kit::test]
fn refresh_starts_over_when_the_server_has_no_more(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    serve(&server, 100..110);
    let (view, cx) = open(cx, &server, true);

    let button = cx.debug_bounds("recommendations-refresh").unwrap();
    cx.simulate_click(button.center(), Modifiers::default());

    wait_until(cx, |_| {
        server
            .requests_to("GET", "/playlists/p/recommendations/items")
            .len()
            == 3
    });
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !view.recommendations.is_loading)
    });
    let requests = server.requests_to("GET", "/playlists/p/recommendations/items");
    assert_eq!(requests[2].query("offset"), "0");
    assert_eq!(visible_ids(&view, cx), (100..110).collect::<Vec<_>>());
}

#[gpui_kit::test]
fn adding_a_recommendation_puts_it_in_the_playlist_and_takes_it_off_the_list(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    serve(&server, 100..130);
    let (view, cx) = open(cx, &server, true);

    let add = cx.debug_bounds("track-add-current-1000001").unwrap();
    cx.simulate_click(add.center(), Modifiers::default());
    redraw(cx);

    assert!(!visible_ids(&view, cx).contains(&101));
    wait_until(cx, |_| server.state().playlists["p"].items == [1, 2, 101]);
    let request = &server.requests_to("POST", "/playlists/p/items")[0];
    assert_eq!(request.form("onDupes"), "FAIL");
    wait_until(cx, |cx| list_track_ids(&view, cx) == [1, 2, 101]);
    cx.update(|_, cx| {
        assert_eq!(
            Toaster::global(cx).read(cx).messages(),
            [(
                ToastKind::Success,
                "Added \"tracks 101\" to playlist".to_string()
            )]
        );
    });
}

#[gpui_kit::test]
fn a_rejected_add_brings_the_recommendation_back(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    serve(&server, 100..105);
    server.fail_next(
        "POST",
        "/playlists/p/items",
        Fault::Status(500, "{}".into()),
    );
    let held_reply = server.hold_next("POST", "/playlists/p/items");
    let (view, cx) = open(cx, &server, true);

    let add = cx.debug_bounds("track-add-current-1000001").unwrap();
    cx.simulate_click(add.center(), Modifiers::default());
    assert!(!visible_ids(&view, cx).contains(&101));

    held_reply.release();
    wait_until(cx, |cx| visible_ids(&view, cx).contains(&101));
    cx.update(|_, cx| {
        assert_eq!(
            Toaster::global(cx).read(cx).messages(),
            [(ToastKind::Error, "Failed to add track".to_string())]
        );
    });
    assert_eq!(server.state().playlists["p"].items, [1, 2]);
}

#[gpui_kit::test]
fn a_playlist_of_someone_else_offers_no_add_button(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    serve(&server, 100..130);
    let (_, cx) = open(cx, &server, false);

    assert!(cx.debug_bounds(FIRST_ROW).is_some());
    assert!(cx.debug_bounds("track-add-current-1000000").is_none());
}

#[gpui_kit::test]
fn a_failed_refresh_keeps_the_current_recommendations(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    serve(&server, 100..110);
    let (view, cx) = open(cx, &server, true);
    for _ in 0..2 {
        server.fail_next(
            "GET",
            "/playlists/p/recommendations/items",
            Fault::Status(500, "{}".into()),
        );
    }

    let button = cx.debug_bounds("recommendations-refresh").unwrap();
    cx.simulate_click(button.center(), Modifiers::default());

    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !view.recommendations.is_loading)
    });
    assert_eq!(visible_ids(&view, cx), (100..110).collect::<Vec<_>>());
}
