use gpui_kit::{point, px, Modifiers, TestAppContext};

use super::{
    click, click_button, is_button_active, open_drawer, press, settle, LYRICS_BUTTON, QUEUE_BUTTON,
};
use crate::collection::test_support::wait_until;
use crate::menu::{MediaTarget, MenuAnchor, MenuHost, MenuTarget};
use crate::navigation::AppView;
use crate::now_playing::test_support::{advance_and_draw, draw, is_open, open_layout, open_root};
use crate::now_playing::{Drawer, DrawerTab};
use crate::window_chrome::TitleBarMode;

#[gpui_kit::test]
fn the_player_bar_buttons_open_and_close_the_drawer_with_their_tab(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1, 2]);
    assert!(!is_open(cx));

    click_button(cx, QUEUE_BUTTON);
    assert!(is_open(cx));
    assert!(is_button_active(cx, QUEUE_BUTTON));
    assert!(!is_button_active(cx, LYRICS_BUTTON));

    click_button(cx, LYRICS_BUTTON);
    assert!(is_open(cx));
    assert!(is_button_active(cx, LYRICS_BUTTON));
    assert!(!is_button_active(cx, QUEUE_BUTTON));

    click_button(cx, LYRICS_BUTTON);
    assert!(!is_open(cx));
    assert!(!is_button_active(cx, LYRICS_BUTTON));
}

#[gpui_kit::test]
fn the_cover_in_the_player_bar_toggles_the_drawer(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);

    click(cx, "track-art");
    assert!(is_open(cx));
    settle(cx);
    assert!(cx.debug_bounds("drawer-panel").is_some());

    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(false, cx)));
    click(cx, "track-art");
    assert!(is_open(cx));
}

#[gpui_kit::test]
fn escape_closes_a_menu_over_the_drawer_before_the_drawer(cx: &mut TestAppContext) {
    let cx = open_root(cx, TitleBarMode::Native);
    open_drawer(cx);
    cx.update(|window, cx| {
        let target = MenuTarget::Media(MediaTarget::Artist {
            artist_id: 9,
            name: "Daft Punk".into(),
        });
        MenuHost::open(
            target,
            MenuAnchor::Cursor(point(px(300.), px(300.))),
            window,
            cx,
        );
    });
    draw(cx);

    press(cx, "escape");
    assert!(!cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open()));
    assert!(is_open(cx));

    press(cx, "escape");
    assert!(!is_open(cx));
}

#[gpui_kit::test]
fn escape_closes_the_drawer_before_it_leaves_fullscreen(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    cx.update(|window, _| window.toggle_fullscreen());

    press(cx, "escape");
    assert!(!is_open(cx));
    assert!(cx.update(|window, _| window.is_fullscreen()));

    press(cx, "escape");
    assert!(!cx.update(|window, _| window.is_fullscreen()));
}

#[gpui_kit::test]
fn the_close_button_and_a_backdrop_click_close_the_drawer(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    click(cx, "drawer-close");
    assert!(!is_open(cx));
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        cx.debug_bounds("drawer-panel").is_none()
    });

    cx.update(|_, cx| {
        Drawer::global(cx).update(cx, |drawer, cx| {
            drawer.set_open(true, cx);
            drawer.hold_slide(0.5, cx);
        })
    });
    draw(cx);
    let panel = cx.debug_bounds("drawer-panel").unwrap();
    assert!(panel.origin.y > px(100.), "the panel is still sliding in");
    cx.simulate_click(point(px(600.), px(10.)), Modifiers::default());
    assert!(!is_open(cx));
}

#[gpui_kit::test]
fn a_click_inside_the_panel_keeps_the_drawer_open(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    let title = cx.debug_bounds("drawer-title").unwrap();
    cx.simulate_click(title.center(), Modifiers::default());
    assert!(is_open(cx));
}

#[gpui_kit::test]
fn the_chosen_tab_is_kept_while_the_drawer_is_closed(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    click(cx, "drawer-tab-Credits");
    click(cx, "drawer-close");
    assert!(!is_open(cx));

    click(cx, "track-art");

    assert!(is_open(cx));
    assert_eq!(
        cx.update(|_, cx| Drawer::global(cx).read(cx).tab(cx)),
        DrawerTab::Credits
    );
}

#[gpui_kit::test]
fn navigating_closes_the_drawer(cx: &mut TestAppContext) {
    let (fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    fixture.layout.update(cx, |layout, cx| {
        layout.navigate(
            AppView::Album {
                album_id: 901,
                title: "Album 1".into(),
            },
            cx,
        )
    });
    assert!(!is_open(cx));

    open_drawer(cx);
    fixture.layout.update(cx, |layout, cx| layout.go_back(cx));
    assert!(!is_open(cx));
}

#[gpui_kit::test]
fn nothing_is_drawn_while_no_track_is_loaded(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[]);
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    draw(cx);
    assert!(cx.debug_bounds("drawer-panel").is_none());
}

#[gpui_kit::test]
fn going_back_with_no_history_keeps_the_drawer_open(cx: &mut TestAppContext) {
    let (fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    fixture.layout.update(cx, |layout, cx| layout.go_back(cx));
    assert!(is_open(cx));
}
