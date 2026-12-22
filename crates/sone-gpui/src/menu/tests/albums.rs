use gpui_kit::{point, px, TestAppContext};

use super::{click, finish_animations, open_window, wait_for_toast};
use crate::collection::test_support::connect_library;
use crate::menu::{MediaTarget, MenuAnchor, MenuHost, MenuTarget};
use crate::toast::ToastKind;

#[gpui_kit::test]
fn an_album_menu_queues_every_track_past_an_empty_page(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server
        .state()
        .album_tracks
        .insert(7, (1..=250).collect::<Vec<u64>>());
    server.state().unavailable_track_ids = [3].into_iter().chain(101..=200).collect();
    let cx = open_window(cx, None);
    cx.update(|window, cx| {
        let target = MenuTarget::Media(MediaTarget::Album {
            album_id: 7,
            title: "Discovery".into(),
        });
        MenuHost::open(
            target,
            MenuAnchor::Cursor(point(px(100.), px(100.))),
            window,
            cx,
        );
    });
    finish_animations(cx);

    click(cx, "menu-AddToQueue");

    wait_for_toast(cx, ToastKind::Success, "Added \"Discovery\" to queue");
    let queue_len = cx.update(|_, cx| {
        let host = MenuHost::global(cx);
        let player = host.read(cx).player.read(cx);
        player.queue_len()
    });
    assert_eq!(queue_len, 149);
    let offsets = server.requested_offsets("/albums/7/tracks");
    assert_eq!(offsets, ["0", "100", "200"]);
}

#[gpui_kit::test]
fn an_album_menu_queues_every_page_of_its_tracks(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server
        .state()
        .album_tracks
        .insert(7, (1..=250).collect::<Vec<u64>>());
    let cx = open_window(cx, None);
    cx.update(|window, cx| {
        let target = MenuTarget::Media(MediaTarget::Album {
            album_id: 7,
            title: "Discovery".into(),
        });
        MenuHost::open(
            target,
            MenuAnchor::Cursor(point(px(100.), px(100.))),
            window,
            cx,
        );
    });
    finish_animations(cx);

    click(cx, "menu-AddToQueue");

    wait_for_toast(cx, ToastKind::Success, "Added \"Discovery\" to queue");
    let queue_len = cx.update(|_, cx| {
        let host = MenuHost::global(cx);
        let player = host.read(cx).player.read(cx);
        player.queue_len()
    });
    assert_eq!(queue_len, 250);
}
