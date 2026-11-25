use gpui_kit::{AppContext, ScrollHandle, TestAppContext};
use serde_json::json;
use tidal_client::tidal_api::FavoriteKind;

use super::ArtistView;
use crate::collection::test_support::{connect_library, wait_until};
use crate::collection::Library;
use crate::pages::loading::LoadState;
use crate::pages::test_support::{click, is_shown, open_page, open_player, read_bounds};
use crate::pages::PageScroll;

#[gpui_kit::test]
fn following_an_artist_from_the_header_reaches_the_library(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let player = open_player(cx);
    let view = cx.new(|cx| {
        ArtistView::new(
            9,
            "Daft Punk".into(),
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    let page = json!({ "artist": { "id": 9, "name": "Daft Punk" }, "rows": [] });
    view.update(cx, |view, cx| view.apply(Ok(page), cx));

    click(cx, "artist-follow");

    wait_until(cx, |_| server.state().is_liked("artists", 9));
    assert!(cx.update(|_, cx| Library::global(cx)
        .read(cx)
        .is_favorite(FavoriteKind::Artist, "9")));
}

#[gpui_kit::test]
fn the_more_button_of_an_artist_header_opens_its_menu(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let player = open_player(cx);
    let view = cx.new(|cx| {
        ArtistView::new(
            9,
            "Daft Punk".into(),
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    let page = json!({ "artist": { "id": 9, "name": "Daft Punk" }, "rows": [] });
    view.update(cx, |view, cx| view.apply(Ok(page), cx));

    click(cx, "artist-more");

    assert!(is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn an_artist_loads_behind_five_top_tracks_and_ten_albums(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        ArtistView::new(
            9,
            "Daft Punk".into(),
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

    assert!(is_shown(cx, "skeleton-artist-track-4"));
    assert!(!is_shown(cx, "skeleton-artist-track-5"));
    assert!(is_shown(cx, "skeleton-artist-card-9"));
    assert!(!is_shown(cx, "skeleton-artist-card-10"));
}

#[gpui_kit::test]
fn an_artist_without_content_gets_an_icon_and_a_hint(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let player = open_player(cx);
    let view = cx.new(|cx| {
        ArtistView::new(
            9,
            "Daft Punk".into(),
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    let page = json!({ "artist": { "id": 9, "name": "Daft Punk" }, "rows": [] });
    view.update(cx, |view, cx| view.apply(Ok(page), cx));

    assert_eq!(
        read_bounds(cx, "artist-empty").size.height,
        gpui_kit::px(248.)
    );
}

#[gpui_kit::test]
fn the_hero_text_stacks_like_the_web_header(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let player = open_player(cx);
    let view = cx.new(|cx| {
        ArtistView::new(
            9,
            "Daft Punk".into(),
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    let page = json!({
        "item": { "data": { "name": "Daft Punk" } },
        "header": { "biography": { "text": "Bio", "source": "TiVo" }, "followersAmount": 12345 },
        "items": [],
    });
    view.update(cx, |view, cx| view.apply(Ok(page), cx));

    let read_more = read_bounds(cx, "artist-read-more");
    let follow = read_bounds(cx, "artist-follow");

    assert_eq!(f32::from(follow.origin.y - read_more.bottom()), 28.);
}
