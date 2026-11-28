use gpui_kit::base::Root;
use gpui_kit::{AppContext, Styled, TestAppContext};
use tokio::sync::mpsc::unbounded_channel;

use super::MainWindow;
use crate::appearance::{apply_theme, ui_font, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::connect_library;
use crate::idle_inhibition::{Command, IdleInhibition};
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

#[gpui_kit::test]
fn a_new_title_bar_mode_reaches_the_open_window_and_the_next_one(cx: &mut TestAppContext) {
    open_main_window(cx);
    let view = cx.update(|cx| cx.global::<MainWindow>().view.clone().unwrap());
    assert_eq!(
        view.read_with(cx, |view, _| view.title_bar_mode()),
        TitleBarMode::Native
    );

    cx.update(|cx| MainWindow::apply_title_bar_mode(TitleBarMode::Hidden, cx));

    assert_eq!(
        view.read_with(cx, |view, _| view.title_bar_mode()),
        TitleBarMode::Hidden
    );
    assert_eq!(
        cx.update(|cx| MainWindow::title_bar_mode(cx)),
        TitleBarMode::Hidden
    );
    close_window(cx);
    cx.update(MainWindow::show);
    assert_eq!(
        view.read_with(cx, |view, _| view.title_bar_mode()),
        TitleBarMode::Hidden
    );
}

#[gpui_kit::test]
fn the_window_root_carries_the_ui_font_fallbacks(cx: &mut TestAppContext) {
    open_main_window(cx);
    let handle = cx.update(|cx| cx.global::<MainWindow>().handle.unwrap());
    let fallbacks = cx.update(|cx| {
        handle
            .downcast::<Root>()
            .unwrap()
            .update(cx, |root, _, _| root.style().text.font_fallbacks.clone())
            .unwrap()
    });
    assert_eq!(fallbacks, ui_font().fallbacks);
}

#[gpui_kit::test]
fn the_idle_inhibitor_leaves_a_closed_window_and_follows_the_next_one(cx: &mut TestAppContext) {
    open_main_window(cx);
    let mut commands = cx.update(IdleInhibition::init_with_commands);

    cx.update(|cx| {
        let handle = cx.global::<MainWindow>().handle.unwrap();
        handle
            .update(cx, |_, window, cx| {
                MainWindow::prepare_close(window, cx);
                window.remove_window();
            })
            .unwrap();
    });
    cx.run_until_parked();
    assert!(matches!(commands.try_recv(), Ok(Command::ReleaseSurface)));
    assert!(commands.try_recv().is_err());

    cx.update(MainWindow::show);
    assert!(matches!(commands.try_recv(), Ok(Command::AttachSurface)));
}
