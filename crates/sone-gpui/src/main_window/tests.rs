use gpui_kit::{AppContext, TestAppContext};
use tokio::sync::mpsc::unbounded_channel;

use super::MainWindow;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::connect_library;
use crate::playback::Player;
use crate::window_chrome::TitleBarMode;

fn open_main_window(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    let (_, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| {
        MainWindow::init(player, TitleBarMode::Native, true, cx);
        MainWindow::show(cx);
    });
}

fn close_window(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let handle = cx.global::<MainWindow>().handle.unwrap();
        handle
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_window_opened_again_shows_the_same_root_view(cx: &mut TestAppContext) {
    open_main_window(cx);
    let (view, first_handle) = cx.update(|cx| {
        let state = cx.global::<MainWindow>();
        (state.view.clone().unwrap(), state.handle.unwrap())
    });

    close_window(cx);
    assert_eq!(cx.update(|cx| cx.windows().len()), 0);
    cx.update(MainWindow::show);

    let state = cx.update(|cx| {
        let state = cx.global::<MainWindow>();
        (state.view.clone().unwrap(), state.handle.unwrap())
    });
    assert_eq!(state.0, view);
    assert_ne!(state.1, first_handle);
    assert_eq!(view.read_with(cx, |view, _| view.window_handle()), state.1);
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
}

#[gpui_kit::test]
fn showing_an_open_window_opens_no_second_one(cx: &mut TestAppContext) {
    open_main_window(cx);

    cx.update(MainWindow::show);

    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
}
