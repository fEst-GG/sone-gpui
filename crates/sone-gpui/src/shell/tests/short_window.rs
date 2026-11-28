use gpui_kit::{point, px, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext};
use sone_store::{OfflineCollection, OfflineState};
use sone_sync::{SyncMode, SyncScope};

use super::layout_class::{open_playing_layout, resize, ServerGuard};
use super::{click, current_view};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::navigation::{AppView, FeedUnseen};
use crate::offline::Downloads;

const MIN_LIST_HEIGHT: f32 = 119.;

pub(super) fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(super) fn scroll(
    cx: &mut VisualTestContext,
    position: gpui_kit::Point<gpui_kit::Pixels>,
    x: f32,
    y: f32,
) {
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(x), px(y))),
        ..Default::default()
    });
    draw(cx);
}

fn sync(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        let sync = collection.sync(SyncMode::Delta, SyncScope::All);
        AppState::global(cx).block_on(sync).ok();
    });
    cx.run_until_parked();
    draw(cx);
}

pub(super) fn show_offline_status(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        cx.global::<ServerGuard>().0.state().like("tracks", 1);
        let collection = AppState::global(cx).collection.clone();
        collection
            .enable_offline(&OfflineCollection::LovedTracks)
            .unwrap();
    });
    wait_until(cx, |cx| {
        sync(cx);
        cx.update(|_, cx| Downloads::global(cx).read(cx).count(OfflineState::Ready) == 1)
    });
    cx.update(|_, cx| AppState::global(cx).http.block("no route"));
    wait_until(cx, |cx| {
        sync(cx);
        cx.debug_bounds("offline-notice").is_some()
    });
}

#[gpui_kit::test]
fn library_controls_stay_clear_of_the_offline_strip_in_a_short_window(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, 1240., 380.);
    show_offline_status(cx);
    let strip = cx.debug_bounds("offline-status").unwrap();
    let search = cx.debug_bounds("library-search").unwrap();
    let list = cx.debug_bounds("library-list").unwrap();
    assert!(search.bottom() <= list.top());
    assert!(list.bottom() <= strip.top(), "{list:?} {strip:?}");
}

#[gpui_kit::test]
fn the_sort_menu_stays_usable_when_the_library_area_is_squeezed(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, 1240., 380.);
    for selector in ["library-sort", "view-option-Grid"] {
        let bounds = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(bounds.center(), Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert!(cx.debug_bounds("library-picker-menu").is_none());
}

#[gpui_kit::test]
fn the_library_list_keeps_its_room_in_short_windows(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    for height in [440., 380.] {
        resize(cx, 1240., height);
        let list = cx.debug_bounds("library-list").unwrap();
        assert!(
            f32::from(list.size.height) >= MIN_LIST_HEIGHT,
            "{height}: {list:?}"
        );
        let sidebar = cx.debug_bounds("sidebar").unwrap();
        scroll(cx, sidebar.center(), 0., -2000.);
        let list = cx.debug_bounds("library-list").unwrap();
        assert!(
            list.bottom() <= sidebar.bottom(),
            "{height}: {list:?} {sidebar:?}"
        );
        assert!(
            list.top() >= sidebar.top(),
            "{height}: {list:?} {sidebar:?}"
        );
    }
}

#[gpui_kit::test]
fn the_navigation_is_one_row_of_icons_in_a_short_window(cx: &mut TestAppContext) {
    let (layout, cx) = open_playing_layout(cx);
    resize(cx, 1240., 900.);
    let tall_home = cx.debug_bounds("nav-home").unwrap();
    let tall_explore = cx.debug_bounds("nav-explore").unwrap();
    assert!(tall_explore.top() >= tall_home.bottom());

    resize(cx, 1240., 440.);
    let home = cx.debug_bounds("nav-home").unwrap();
    let explore = cx.debug_bounds("nav-explore").unwrap();
    let feed = cx.debug_bounds("nav-feed").unwrap();
    assert_eq!((home.top(), explore.top()), (feed.top(), feed.top()));
    assert!(home.right() <= explore.left() && explore.right() <= feed.left());
    assert!(cx.debug_bounds("feed-unseen-dot").is_none());

    cx.update(|_, cx| FeedUnseen::global(cx).update(cx, |unseen, cx| unseen.set_count(2, cx)));
    draw(cx);
    assert!(cx.debug_bounds("feed-unseen-dot").is_some());

    click(cx, "nav-explore");
    assert_eq!(current_view(&layout, cx), AppView::Explore);
    assert!(cx.debug_bounds("nav-active-explore").is_some());
    assert!(cx.debug_bounds("nav-active-home").is_none());
}

#[gpui_kit::test]
fn the_sidebar_stays_full_in_a_short_but_not_cramped_window(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, 1240., 680.);
    let home = cx.debug_bounds("nav-home").unwrap();
    let explore = cx.debug_bounds("nav-explore").unwrap();
    let feed = cx.debug_bounds("nav-feed").unwrap();
    assert!(explore.top() >= home.bottom() && feed.top() >= explore.bottom());
    let first = cx.debug_bounds("library-chip-playlists").unwrap();
    let last = cx.debug_bounds("library-chip-downloaded").unwrap();
    assert!(last.top() > first.top());

    resize(cx, 1240., 540.);
    let home = cx.debug_bounds("nav-home").unwrap();
    let feed = cx.debug_bounds("nav-feed").unwrap();
    assert_eq!(home.top(), feed.top());
}

#[gpui_kit::test]
fn the_chips_scroll_on_one_row_in_a_short_window(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, 1240., 900.);
    let first = cx.debug_bounds("library-chip-playlists").unwrap();
    let last = cx.debug_bounds("library-chip-downloaded").unwrap();
    assert!(last.top() > first.top());

    resize(cx, 1240., 440.);
    let first = cx.debug_bounds("library-chip-playlists").unwrap();
    let last = cx.debug_bounds("library-chip-downloaded").unwrap();
    let sidebar = cx.debug_bounds("sidebar").unwrap();
    assert_eq!(last.top(), first.top());
    assert!(last.right() > sidebar.right());

    scroll(cx, first.center(), -300., 0.);
    let scrolled = cx.debug_bounds("library-chip-downloaded").unwrap();
    assert!(
        scrolled.right() <= sidebar.right(),
        "{scrolled:?} {sidebar:?}"
    );
}

#[gpui_kit::test]
fn the_offline_notice_and_the_storage_share_a_line_in_a_short_window(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, 1240., 900.);
    show_offline_status(cx);
    let notice = cx.debug_bounds("offline-notice").unwrap();
    let queue = cx.debug_bounds("download-queue").unwrap();
    assert!(queue.top() >= notice.bottom());

    resize(cx, 1240., 440.);
    let notice = cx.debug_bounds("offline-notice").unwrap();
    let queue = cx.debug_bounds("download-queue").unwrap();
    assert!(queue.left() >= notice.right());
    assert!(notice.top() < queue.bottom() && queue.top() < notice.bottom());
    assert!(cx.debug_bounds("remove-downloads").is_some());
}

#[gpui_kit::test]
fn the_rail_keeps_its_list_in_view_in_a_short_window(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, 800., 380.);
    let sidebar = cx.debug_bounds("sidebar").unwrap();
    scroll(cx, sidebar.center(), 0., -2000.);
    let list = cx.debug_bounds("library-list").unwrap();
    assert!(f32::from(list.size.height) >= MIN_LIST_HEIGHT, "{list:?}");
    assert!(list.bottom() <= sidebar.bottom(), "{list:?} {sidebar:?}");
}
