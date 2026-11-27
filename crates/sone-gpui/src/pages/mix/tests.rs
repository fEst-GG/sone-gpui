use gpui_kit::{AppContext, ScrollHandle, TestAppContext};
use serde_json::json;

use super::MixView;
use crate::collection::test_support::{connect_library, wait_until};
use crate::navigation::MixInfo;
use crate::pages::loading::LoadState;
use crate::pages::test_support::{click, is_shown, open_page, open_player};
use crate::pages::PageScroll;

mod sticky;

#[gpui_kit::test]
fn adding_a_mix_from_its_header_reaches_the_library(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let player = open_player(cx);
    let info = MixInfo {
        title: "Daily Mix".into(),
        ..Default::default()
    };
    let view = cx.new(|cx| {
        MixView::new(
            "mix-1".into(),
            Some(info),
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    view.update(cx, |view, cx| view.apply(Ok(json!({ "tracks": [] })), cx));

    click(cx, "Add");

    wait_until(cx, |_| {
        server.state().mixes.iter().any(|(id, _)| id == "mix-1")
    });
    assert!(is_shown(cx, "Added"));
}

#[gpui_kit::test]
fn the_more_button_of_a_mix_header_opens_its_menu(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let player = open_player(cx);
    let view = cx.new(|cx| {
        MixView::new(
            "mix-1".into(),
            None,
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    view.update(cx, |view, cx| view.apply(Ok(json!({ "tracks": [] })), cx));

    click(cx, "More");

    assert!(is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn a_mix_loads_behind_the_detail_skeleton(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        MixView::new(
            "mix-1".into(),
            None,
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    view.update(cx, |view, cx| {
        view.state = LoadState::Loading;
        cx.notify();
    });

    assert!(is_shown(cx, "skeleton-detail-row-7"));
}
