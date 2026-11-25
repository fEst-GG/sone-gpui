use gpui_kit::{TestAppContext, VisualTestContext};
use serde_json::json;
use tidal_client::settings::Settings;

use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::main_window::MainWindow;
use crate::settings::AppSettings;
use crate::settings_sheet::tests::{click, draw, open_sheet, press};
use crate::window_chrome::TitleBarMode;

fn open_general(
    cx: &mut TestAppContext,
    mode: TitleBarMode,
) -> (
    crate::settings_sheet::tests::Fixture,
    &mut VisualTestContext,
) {
    let (fixture, cx) = open_sheet(cx, (1200., 900.));
    let player = fixture.sheet.read_with(cx, |sheet, _| sheet.player.clone());
    cx.update(|_, cx| MainWindow::init(player, mode, true, cx));
    click(cx, "settings-tab-general");
    (fixture, cx)
}

fn read_stored(cx: &mut VisualTestContext) -> Settings {
    cx.update(|_, cx| AppState::global(cx).settings_file.load().unwrap())
}

fn read_hide_preference(cx: &mut VisualTestContext) -> Option<serde_json::Value> {
    cx.update(|_, cx| {
        AppState::global(cx)
            .collection
            .store()
            .preference("hide-title-bar")
            .unwrap()
    })
}

fn is_mode(cx: &mut VisualTestContext, mode: TitleBarMode) -> bool {
    cx.update(|_, cx| MainWindow::title_bar_mode(cx)) == mode
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

#[gpui_kit::test]
fn the_current_title_bar_mode_is_marked(cx: &mut TestAppContext) {
    let (_, cx) = open_general(cx, TitleBarMode::Hidden);

    assert!(is_shown(cx, "title-bar-hidden-selected"));
    assert!(!is_shown(cx, "title-bar-system-selected"));
    assert!(!is_shown(cx, "title-bar-custom-selected"));
}

#[gpui_kit::test]
fn choosing_the_custom_bar_turns_the_native_one_off_and_applies_it(cx: &mut TestAppContext) {
    let (_, cx) = open_general(cx, TitleBarMode::Native);
    cx.update(|_, cx| {
        AppState::global(cx)
            .settings_file
            .update(|settings| settings.decorations = true)
            .unwrap();
    });

    click(cx, "title-bar-custom");
    wait_until(cx, |cx| {
        !read_stored(cx).decorations && is_mode(cx, TitleBarMode::Custom)
    });
    cx.run_until_parked();
    draw(cx);

    assert_eq!(
        cx.update(|_, cx| MainWindow::title_bar_mode(cx)),
        TitleBarMode::Custom
    );
    assert_eq!(read_hide_preference(cx), Some(json!(false)));
    assert!(is_shown(cx, "title-bar-custom-selected"));
}

#[gpui_kit::test]
fn choosing_the_hidden_bar_stores_the_preference_and_keeps_decorations_off(
    cx: &mut TestAppContext,
) {
    let (_, cx) = open_general(cx, TitleBarMode::Native);

    click(cx, "title-bar-hidden");
    wait_until(cx, |cx| {
        read_hide_preference(cx) == Some(json!(true)) && is_mode(cx, TitleBarMode::Hidden)
    });
    cx.run_until_parked();
    draw(cx);

    assert!(!read_stored(cx).decorations);
    assert_eq!(
        cx.update(|_, cx| MainWindow::title_bar_mode(cx)),
        TitleBarMode::Hidden
    );
    assert!(is_shown(cx, "title-bar-hidden-selected"));
}

#[gpui_kit::test]
fn choosing_the_system_bar_turns_native_decorations_on_and_the_hiding_off(cx: &mut TestAppContext) {
    let (_, cx) = open_general(cx, TitleBarMode::Hidden);

    click(cx, "title-bar-system");
    wait_until(cx, |cx| {
        read_stored(cx).decorations && is_mode(cx, TitleBarMode::Native)
    });
    cx.run_until_parked();
    draw(cx);

    assert_eq!(read_hide_preference(cx), Some(json!(false)));
    assert_eq!(
        cx.update(|_, cx| MainWindow::title_bar_mode(cx)),
        TitleBarMode::Native
    );
}

#[gpui_kit::test]
fn a_title_bar_row_answers_the_keyboard(cx: &mut TestAppContext) {
    let (_, cx) = open_general(cx, TitleBarMode::Native);
    click(cx, "title-bar-system");
    cx.simulate_keystrokes("tab");

    press(cx, "enter");

    wait_until(cx, |cx| is_mode(cx, TitleBarMode::Custom));
}

#[gpui_kit::test]
fn close_to_tray_follows_the_switch_both_ways(cx: &mut TestAppContext) {
    let (_, cx) = open_general(cx, TitleBarMode::Custom);
    assert!(!read_stored(cx).minimize_to_tray);

    click(cx, "close-to-tray-switch");
    wait_until(cx, |cx| {
        cx.update(|_, cx| AppSettings::global(cx).read(cx).get().minimize_to_tray)
    });
    draw(cx);
    click(cx, "close-to-tray-switch");

    wait_until(cx, |cx| !read_stored(cx).minimize_to_tray);
}

#[gpui_kit::test]
fn choosing_the_system_bar_marks_the_old_settings_file_as_migrated(cx: &mut TestAppContext) {
    let (_, cx) = open_general(cx, TitleBarMode::Custom);
    cx.update(|_, cx| {
        AppState::global(cx)
            .settings_file
            .update(|settings| settings.titlebar_migration_v1 = false)
            .unwrap();
    });

    click(cx, "title-bar-system");

    wait_until(cx, |cx| read_stored(cx).decorations);
    assert!(read_stored(cx).titlebar_migration_v1);
}

#[gpui_kit::test]
fn choosing_the_bar_that_is_already_active_writes_nothing(cx: &mut TestAppContext) {
    let (_, cx) = open_general(cx, TitleBarMode::Custom);

    click(cx, "title-bar-custom");
    cx.run_until_parked();

    assert_eq!(read_hide_preference(cx), None);
}

#[gpui_kit::test]
fn a_failed_save_leaves_the_hiding_preference_as_it_was(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let (_, cx) = open_general(cx, TitleBarMode::Custom);
    let directory = cx.update(|_, cx| {
        AppState::global(cx)
            .settings_file
            .path()
            .parent()
            .unwrap()
            .to_path_buf()
    });
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o500)).unwrap();

    click(cx, "title-bar-hidden");
    cx.run_until_parked();
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700)).unwrap();
    wait_until(cx, |cx| read_hide_preference(cx) == Some(json!(false)));

    assert_eq!(
        cx.update(|_, cx| MainWindow::title_bar_mode(cx)),
        TitleBarMode::Custom
    );
}
