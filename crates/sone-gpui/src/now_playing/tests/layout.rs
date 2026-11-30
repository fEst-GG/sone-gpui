use gpui_kit::{px, size, Pixels, TestAppContext};

use super::{apply_window_size, open_drawer, settle};
use crate::collection::test_support::wait_until;
use crate::now_playing::test_support::{advance_and_draw, draw, open_layout, open_root};
use crate::now_playing::Drawer;
use crate::window_chrome::TitleBarMode;

#[gpui_kit::test]
fn the_panel_slides_in_and_is_removed_after_it_slid_out(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    assert!(cx.debug_bounds("drawer-panel").is_none());
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    draw(cx);
    let initial_top = cx.debug_bounds("drawer-panel").unwrap().origin.y;
    settle(cx);
    let final_top = cx.debug_bounds("drawer-panel").unwrap().origin.y;
    assert!(initial_top > final_top);
    assert!(final_top.abs() < px(1.));

    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.close(cx)));
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        cx.debug_bounds("drawer-panel").is_none()
    });
}

#[gpui_kit::test]
fn the_cover_fills_the_column_and_the_tabs_stay_on_one_line_when_narrow(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    let cover = cx.debug_bounds("drawer-cover").unwrap();
    assert_eq!(cover.size.width, px(460.));
    assert_eq!(cover.size.height, px(460.));

    cx.simulate_resize(size(px(700.), px(800.)));
    draw(cx);
    let queue = cx.debug_bounds("drawer-tab-Play queue").unwrap();
    let credits = cx.debug_bounds("drawer-tab-Credits").unwrap();
    assert_eq!(credits.origin.y, queue.origin.y);
    assert!(cx.debug_bounds("drawer-close").is_some());
}

#[gpui_kit::test]
fn the_tabs_fit_a_narrow_drawer_with_only_the_active_label(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    apply_window_size(cx, 1800., 800.);
    let labeled_lyrics = cx.debug_bounds("drawer-tab-Lyrics").unwrap();

    for width in [1800., 1200., 580.] {
        apply_window_size(cx, width, 800.);
        let row = cx.debug_bounds("drawer-tabs").unwrap();
        let credits = cx.debug_bounds("drawer-tab-Credits").unwrap();
        assert!(
            credits.right() <= row.right(),
            "{width}: {credits:?} {row:?}"
        );
    }
    let queue = cx.debug_bounds("drawer-tab-Play queue").unwrap();
    let lyrics = cx.debug_bounds("drawer-tab-Lyrics").unwrap();
    assert!(lyrics.size.width < labeled_lyrics.size.width);
    assert!(queue.size.width > lyrics.size.width);
    assert_eq!(lyrics.size.height, queue.size.height);
}

#[gpui_kit::test]
fn the_tab_labels_return_after_leaving_the_mobile_layout(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    apply_window_size(cx, 580., 800.);
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.toggle(cx)));
    draw(cx);
    let icon_only_lyrics = cx.debug_bounds("drawer-tab-Lyrics").unwrap();

    apply_window_size(cx, 1400., 800.);
    let lyrics = cx.debug_bounds("drawer-tab-Lyrics").unwrap();
    assert!(
        lyrics.size.width > icon_only_lyrics.size.width,
        "{lyrics:?}"
    );
}

fn drawer_top(mode: TitleBarMode, cx: &mut TestAppContext) -> Pixels {
    let cx = open_root(cx, mode);
    open_drawer(cx);
    cx.debug_bounds("now-playing-drawer").unwrap().origin.y
}

#[gpui_kit::test]
fn the_drawer_starts_below_the_custom_title_bar_only(cx: &mut TestAppContext) {
    assert_eq!(drawer_top(TitleBarMode::Custom, cx), px(32.));
    assert_eq!(drawer_top(TitleBarMode::Native, cx), px(0.));
    assert_eq!(drawer_top(TitleBarMode::Hidden, cx), px(0.));
}
