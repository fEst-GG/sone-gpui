use gpui_kit::{px, size, AppContext, Bounds, Entity, Pixels, TestAppContext, VisualTestContext};

use crate::collection::test_support::connect_library;
use crate::deep_link::DeepLinks;
use crate::menu::MenuHost;
use crate::navigation::{AppView, ViewSelected};
use crate::pages::test_support::click;
use crate::playback::Player;
use crate::settings::AppSettings;
use crate::shell::RootView;
use crate::tv::TvMode;
use crate::window_chrome::TitleBarMode;

use super::{draw, press};

fn open_root(cx: &mut TestAppContext) -> &mut VisualTestContext {
    connect_library(cx, |_| {});
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    let (_, cx) = cx.add_window_view(|window, cx| {
        RootView::new(true, TitleBarMode::Native, player, window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    draw(cx);
    cx
}

fn read_window(cx: &mut VisualTestContext) -> (Bounds<Pixels>, bool, bool) {
    cx.update(|window, cx| {
        (
            window.bounds(),
            window.is_fullscreen(),
            cx.active_window().is_some(),
        )
    })
}

fn is_tv_shown(cx: &mut VisualTestContext) -> bool {
    draw(cx);
    cx.debug_bounds("tv-shell").is_some()
}

#[gpui_kit::test]
fn the_user_menu_entry_shows_tv_mode_and_the_rail_exit_returns_to_the_desktop(
    cx: &mut TestAppContext,
) {
    let cx = open_root(cx);
    cx.deactivate_window();
    let initial_window = read_window(cx);

    click(cx, "user-menu-button");
    click(cx, "user-menu-TV mode");
    assert!(is_tv_shown(cx));
    press(
        cx,
        "left down down down down down enter escape escape escape",
    );
    assert!(is_tv_shown(cx));
    press(cx, "left down down down down down down enter");

    assert!(!is_tv_shown(cx));
    assert!(cx.debug_bounds("user-menu-button").is_some());
    assert_eq!(read_window(cx), initial_window);
}

#[gpui_kit::test]
fn a_deep_link_leaves_tv_mode_to_show_its_page(cx: &mut TestAppContext) {
    let cx = open_root(cx);
    cx.update(|_, cx| TvMode::global(cx).update(cx, |mode, cx| mode.set_on(true, cx)));
    assert!(is_tv_shown(cx));

    cx.update(|_, cx| {
        DeepLinks::global(cx).update(cx, |deep_links, cx| {
            deep_links.receive("tidal://album/77".into(), cx)
        })
    });

    assert!(!is_tv_shown(cx));
    assert!(cx.debug_bounds("user-menu-button").is_some());
}

#[gpui_kit::test]
fn leaving_tv_mode_keeps_the_fullscreen_the_user_chose(cx: &mut TestAppContext) {
    let cx = open_root(cx);
    cx.update(|window, _| window.toggle_fullscreen());
    cx.update(|_, cx| TvMode::global(cx).update(cx, |mode, cx| mode.set_on(true, cx)));
    assert!(is_tv_shown(cx));

    press(cx, "escape escape");
    assert!(is_tv_shown(cx));
    press(cx, "left down down down down down down enter");

    assert!(!is_tv_shown(cx));
    assert!(cx.update(|window, _| window.is_fullscreen()));
}

#[gpui_kit::test]
fn a_page_chosen_from_a_menu_in_tv_mode_leaves_the_desktop_where_it_was(cx: &mut TestAppContext) {
    let cx = open_root(cx);
    let read_view = |root: &Entity<RootView>, cx: &mut VisualTestContext| {
        root.read_with(cx, |root, cx| {
            root.layout().unwrap().read(cx).current_view().clone()
        })
    };
    let root = cx.update(|window, _| window.root::<RootView>().flatten().unwrap());
    let desktop_view = read_view(&root, cx);
    cx.update(|_, cx| TvMode::global(cx).update(cx, |mode, cx| mode.set_on(true, cx)));
    let album = AppView::Album {
        album_id: 2,
        title: "Album 2".into(),
    };

    cx.update(|_, cx| MenuHost::global(cx).update(cx, |_, cx| cx.emit(ViewSelected(album))));
    draw(cx);

    assert_eq!(read_view(&root, cx), desktop_view);
}
