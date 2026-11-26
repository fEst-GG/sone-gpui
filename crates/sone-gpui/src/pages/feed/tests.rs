use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::FeedView;
use crate::collection::test_support::{connect_library, wait_until};
use crate::menu::MenuHost;
use crate::pages::loading::CurrentUser;
use crate::pages::test_support::{
    assert_retry_reloads, click, collect_views, fail_page_once, hover, is_shown, open_page,
    open_player, read_bounds, right_click,
};

fn wait_for_requests(feed: &Entity<FeedView>, cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        feed.read_with(cx, |feed, _| {
            feed.has_finished_marking_seen() && feed.has_finished_loading()
        })
    });
}

#[gpui_kit::test]
fn a_right_click_on_a_feed_row_opens_its_context_menu(cx: &mut TestAppContext) {
    let player = open_player(cx);
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let feed = cx.new(|cx| FeedView::new(player, cx));
    let cx = open_page(cx, feed.clone().into());
    wait_for_requests(&feed, cx);
    let items = json!({ "items": [{
        "kind": "album",
        "occurredAt": "2026-11-01T00:00:00Z",
        "item": { "id": 5, "title": "Discovery" }
    }] });
    feed.update(cx, |feed, cx| feed.apply(Ok(items), cx));

    let row = read_bounds(cx, "feed-row-1");
    right_click(cx, row.center());

    assert!(is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn the_more_button_of_a_feed_row_opens_the_menu_without_opening_the_row(cx: &mut TestAppContext) {
    let player = open_player(cx);
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let feed = cx.new(|cx| FeedView::new(player, cx));
    let cx = open_page(cx, feed.clone().into());
    wait_for_requests(&feed, cx);
    let items = json!({ "items": [
        { "kind": "album", "occurredAt": "2026-11-01T00:00:00Z",
          "item": { "id": 5, "title": "Discovery" } },
        { "kind": "something-new", "occurredAt": "2026-11-01T00:00:00Z",
          "item": { "id": 6, "title": "Unknown" } }
    ] });
    feed.update(cx, |feed, cx| feed.apply(Ok(items), cx));
    let opened_views = collect_views(&feed, cx);
    let row = read_bounds(cx, "feed-row-1");
    hover(cx, row.center());

    click(cx, "feed-more-1");

    assert!(is_shown(cx, "context-menu"));
    assert!(opened_views.borrow().is_empty());
    assert!(!is_shown(cx, "feed-more-2"));
}

#[gpui_kit::test]
fn a_feed_row_is_no_longer_marked_open_after_its_menu_closes(cx: &mut TestAppContext) {
    let player = open_player(cx);
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let feed = cx.new(|cx| FeedView::new(player, cx));
    let cx = open_page(cx, feed.clone().into());
    wait_for_requests(&feed, cx);
    let items = json!({ "items": [{
        "kind": "album",
        "occurredAt": "2026-11-01T00:00:00Z",
        "item": { "id": 5, "title": "Discovery" }
    }] });
    feed.update(cx, |feed, cx| feed.apply(Ok(items), cx));
    let row = read_bounds(cx, "feed-row-1");
    hover(cx, row.center());
    click(cx, "feed-more-1");
    assert_eq!(feed.read_with(cx, |feed, _| feed.menu_row), Some(1));

    cx.update(|window, cx| MenuHost::global(cx).update(cx, |host, cx| host.close(window, cx)));

    assert_eq!(feed.read_with(cx, |feed, _| feed.menu_row), None);
}

#[gpui_kit::test]
fn a_feed_group_label_is_as_tall_as_the_web_heading(cx: &mut TestAppContext) {
    let player = open_player(cx);
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let feed = cx.new(|cx| FeedView::new(player, cx));
    let cx = open_page(cx, feed.clone().into());
    wait_for_requests(&feed, cx);
    let items = json!({ "items": [{
        "kind": "album",
        "occurredAt": "2026-11-01T00:00:00Z",
        "item": { "id": 5, "title": "Discovery" }
    }] });
    feed.update(cx, |feed, cx| feed.apply(Ok(items), cx));

    let label = read_bounds(cx, "feed-group-label");

    assert_eq!(f32::from(label.size.height), 20.);
}

#[gpui_kit::test]
fn only_an_openable_feed_row_has_a_play_overlay_on_its_cover(cx: &mut TestAppContext) {
    let player = open_player(cx);
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let feed = cx.new(|cx| FeedView::new(player, cx));
    let cx = open_page(cx, feed.clone().into());
    wait_for_requests(&feed, cx);
    let items = json!({ "items": [
        { "kind": "album", "occurredAt": "2026-11-01T00:00:00Z",
          "item": { "id": 5, "title": "Discovery" } },
        { "occurredAt": "2026-11-01T00:00:00Z",
          "item": { "id": 6, "title": "Unknown" } }
    ] });
    feed.update(cx, |feed, cx| feed.apply(Ok(items), cx));

    assert!(is_shown(cx, "feed-cover-1-play"));
    assert!(!is_shown(cx, "feed-cover-2-play"));
}

#[gpui_kit::test]
fn a_failed_feed_offers_a_retry_that_requests_it_again(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    fail_page_once(&server, "/v2/feed/activities", json!({ "items": [] }));
    let player = open_player(cx);
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let feed = cx.new(|cx| FeedView::new(player, cx));
    let cx = open_page(cx, feed.into());

    assert_retry_reloads(cx, &server, "/v2/feed/activities");
}
