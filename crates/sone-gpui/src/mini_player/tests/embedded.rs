use gpui_kit::{px, size, TestAppContext};

use crate::main_window::MainWindow;
use crate::window_chrome::TitleBarMode;

use super::window::{read_root_background, shows_the_mini_player};
use super::{open_fixture, read_main_handle, read_window_title, visual_of, window_bounds};

#[gpui_kit::test]
fn tiny_changes_only_the_content_of_the_window(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    let handle = read_main_handle(cx);
    let title = read_window_title(cx);
    assert!(read_root_background(cx).is_none());

    for (width, height, has_mini_play, has_tab_bar) in [
        (620., 680., false, true),
        (300., 330., true, false),
        (620., 330., true, false),
        (620., 680., false, true),
    ] {
        cx.simulate_window_resize(handle, size(px(width), px(height)));
        cx.run_until_parked();
        let mut visual = visual_of(cx);
        crate::animation::settle_frames(&mut visual);

        assert_eq!(
            (
                visual.debug_bounds("mini-play").is_some(),
                visual.debug_bounds("tab-bar").is_some()
            ),
            (has_mini_play, has_tab_bar),
            "at {width}x{height}"
        );
        assert_eq!(read_window_title(cx), title, "at {width}x{height}");
        assert!(read_root_background(cx).is_none());
        assert_eq!(window_bounds(cx).size, size(px(width), px(height)));
        assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
        assert!(!shows_the_mini_player(cx));
    }
}

#[gpui_kit::test]
fn the_tier_follows_the_area_below_the_title_bar(cx: &mut TestAppContext) {
    let _fixture = open_fixture(cx, &[1]);
    let handle = read_main_handle(cx);
    cx.update(|cx| MainWindow::apply_title_bar_mode(TitleBarMode::Custom, cx));

    let mut shown = Vec::new();
    for height in [240., 260.] {
        cx.simulate_window_resize(handle, size(px(600.), px(height)));
        cx.run_until_parked();
        let mut visual = visual_of(cx);
        visual.update(|window, cx| window.draw(cx).clear(cx));
        shown.push(visual.debug_bounds("mini-art-area").is_some());
    }

    assert_eq!(shown, [false, true]);
}
