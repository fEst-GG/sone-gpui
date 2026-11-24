use gpui_kit::AppContext;
use gpui_kit::TestAppContext;
use serde_json::json;

use super::FeedView;
use crate::collection::test_support::wait_until;
use crate::pages::loading::CurrentUser;
use crate::pages::test_support::{bounds, is_shown, open_page, open_player, right_click};

#[gpui_kit::test]
fn a_right_click_on_a_feed_row_opens_its_context_menu(cx: &mut TestAppContext) {
    let player = open_player(cx);
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let feed = cx.new(|cx| FeedView::new(player, cx));
    let cx = open_page(cx, feed.clone().into());
    wait_until(cx, |cx| {
        feed.read_with(cx, |feed, _| feed.has_finished_marking_seen())
    });
    let items = json!({ "items": [{
        "kind": "album",
        "occurredAt": "2026-11-01T00:00:00Z",
        "item": { "id": 5, "title": "Discovery" }
    }] });
    feed.update(cx, |feed, cx| feed.apply(Ok(items), cx));

    let row = bounds(cx, "feed-row-1");
    right_click(cx, row.center());

    assert!(is_shown(cx, "context-menu"));
}
