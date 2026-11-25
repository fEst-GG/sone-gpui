use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{point, px, AppContext, Modifiers, TestAppContext};
use tidal_client::tidal_api::FavoriteKind;

use super::{
    click, find, is_shown, make_track, open_track_menu, open_window, wait_for_toast, WINDOW_HEIGHT,
    WINDOW_WIDTH,
};
use crate::collection::test_support::{connect_library, open_library, wait_until};
use crate::collection::Library;
use crate::menu::{MediaTarget, MenuAnchor, MenuHost, MenuTarget};
use crate::navigation::{AppView, ViewSelected};
use crate::playback::{ContentPrefs, Player};
use crate::toast::ToastKind;

#[gpui_kit::test]
fn a_menu_at_the_window_corner_stays_inside_the_window(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let cx = open_window(cx, None);

    open_track_menu(cx, point(px(WINDOW_WIDTH - 10.), px(WINDOW_HEIGHT - 10.)));

    let menu = find(cx, "context-menu");
    assert!(menu.right() <= px(WINDOW_WIDTH - 8.), "{menu:?}");
    assert!(menu.bottom() <= px(WINDOW_HEIGHT), "{menu:?}");
    assert!(menu.top() >= px(8.), "{menu:?}");
}

#[gpui_kit::test]
fn a_press_outside_and_escape_close_the_menu(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let cx = open_window(cx, None);

    open_track_menu(cx, point(px(100.), px(100.)));
    assert!(is_shown(cx, "context-menu"));
    cx.simulate_click(point(px(900.), px(600.)), Modifiers::default());
    assert!(!is_shown(cx, "context-menu"));

    open_track_menu(cx, point(px(100.), px(100.)));
    cx.simulate_keystrokes("escape");
    assert!(!is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn the_keyboard_walks_the_menu_and_its_panel(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let cx = open_window(cx, None);
    open_track_menu(cx, point(px(100.), px(100.)));

    cx.simulate_keystrokes("down down down right");
    assert!(is_shown(cx, "picker"));
    let item = find(cx, "menu-AddToPlaylist");
    let picker = find(cx, "picker");
    assert!(
        picker.left() >= item.right(),
        "{picker:?} covers the menu at {item:?}"
    );

    cx.simulate_keystrokes("escape");
    assert!(!is_shown(cx, "picker"));
    assert!(!is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn a_panel_opens_to_the_left_near_the_right_edge(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let cx = open_window(cx, None);
    open_track_menu(cx, point(px(WINDOW_WIDTH - 300.), px(100.)));

    click(cx, "menu-AddToPlaylist");

    let item = find(cx, "menu-AddToPlaylist");
    let picker = find(cx, "picker");
    assert!(picker.right() <= item.left(), "{picker:?} at {item:?}");
}

#[gpui_kit::test]
fn the_radio_item_opens_the_mix(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let cx = open_window(cx, None);
    let views = Rc::new(RefCell::new(Vec::new()));
    let _subscription = cx.update(|_, cx| {
        let views = views.clone();
        cx.subscribe(&MenuHost::global(cx), move |_, ViewSelected(view), _| {
            views.borrow_mut().push(view.clone());
        })
    });
    open_track_menu(cx, point(px(100.), px(100.)));

    click(cx, "menu-GoToRadio");

    assert!(
        matches!(&views.borrow()[..], [AppView::Mix { mix_id, info: Some(info) }] if mix_id == "radio" && info.title == "tracks 7 Radio")
    );
    assert!(!is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn the_menu_heart_likes_the_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_window(cx, None);
    open_track_menu(cx, point(px(100.), px(100.)));

    click(cx, "menu-ToggleFavorite");

    wait_for_toast(cx, ToastKind::Success, "Added \"tracks 7\" to Loved tracks");
    wait_until(cx, |_| server.state().is_liked("tracks", 7));
    cx.update(|_, cx| {
        assert!(Library::global(cx)
            .read(cx)
            .is_favorite(FavoriteKind::Track, "7"));
    });
}

#[gpui_kit::test]
fn a_video_offers_nothing_the_player_cannot_play(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let cx = open_window(cx, None);
    cx.update(|window, cx| {
        let video = Box::new(make_track(7).track);
        let target = MenuTarget::Media(MediaTarget::Video(video));
        let anchor = MenuAnchor::Cursor(point(px(100.), px(100.)));
        MenuHost::open(target, anchor, window, cx);
    });

    click(cx, "menu-PlayNow");
    click(cx, "menu-PlayNext");
    assert!(is_shown(cx, "context-menu"));

    cx.simulate_keystrokes("home enter");
    wait_until(cx, |cx| is_shown(cx, "picker"));
}

#[gpui_kit::test]
fn a_video_in_a_playlist_cannot_be_queued(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let cx = open_window(cx, None);
    cx.update(|window, cx| {
        let mut target = make_track(7);
        target.track.item_type = Some("video".into());
        let anchor = MenuAnchor::Cursor(point(px(100.), px(100.)));
        MenuHost::open(MenuTarget::Track(Box::new(target)), anchor, window, cx);
    });

    click(cx, "menu-PlayNext");
    click(cx, "menu-AddToQueue");

    assert!(is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn a_blocked_track_cannot_be_queued(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    player.update(cx, |player, cx| {
        player.set_content_prefs(
            ContentPrefs {
                allow_explicit: false,
                allow_ai: true,
            },
            cx,
        )
    });
    let cx = open_window(cx, None);
    cx.update(|window, cx| {
        let mut target = make_track(7);
        target.track.explicit = Some(true);
        let anchor = MenuAnchor::Cursor(point(px(100.), px(100.)));
        MenuHost::open(MenuTarget::Track(Box::new(target)), anchor, window, cx);
    });

    click(cx, "menu-PlayNext");
    click(cx, "menu-AddToQueue");

    assert!(is_shown(cx, "context-menu"));
}
