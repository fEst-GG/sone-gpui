use gpui_kit::base::Root;
use gpui_kit::{
    point, px, size, AppContext, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext,
};

use super::hsv::Hsv;
use sone_core::theme_file::{read_theme_file, ThemeFile};

use crate::appearance::{
    apply_theme, ActiveColors, DerivedTheme, ThemeStore, DEFAULT_THEME, PRESET_THEMES,
};
use crate::collection::test_support::{open_library, wait_until};
use crate::playback::Player;
use crate::settings::AppSettings;
use crate::settings_sheet::tests::{click, draw};
use crate::settings_sheet::{SettingsSheet, TabId};

struct TestDir(#[allow(dead_code)] tempfile::TempDir);

impl gpui_kit::Global for TestDir {}

fn theme_path(cx: &mut VisualTestContext) -> std::path::PathBuf {
    cx.update(|_, cx| ThemeStore::path(cx).unwrap())
}

fn read_file(cx: &mut VisualTestContext) -> ThemeFile {
    let path = theme_path(cx);
    read_theme_file(&path).unwrap().unwrap()
}

fn open_tab(cx: &mut TestAppContext) -> (Entity<SettingsSheet>, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| {
        apply_theme(DEFAULT_THEME, cx);
        let dir = tempfile::tempdir().unwrap();
        ThemeStore::init(dir.path().join("theme.json"), cx);
        cx.set_global(TestDir(dir));
    });
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    let sheet = cx.new(|cx| SettingsSheet::new(TabId::Themes, player, cx));
    let view = sheet.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(size(px(1200.), px(1400.)));
    draw(cx);
    (sheet, cx)
}

fn read_colors(cx: &mut VisualTestContext) -> (String, String) {
    let colors = cx.update(|_, cx| ActiveColors::read(cx));
    (colors.accent, colors.bg_base)
}

fn is_dark(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| DerivedTheme::global(cx).is_dark)
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

fn replace_text(cx: &mut VisualTestContext, selector: &'static str, text: &str) {
    click(cx, selector);
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input(text);
    draw(cx);
}

#[test]
fn hex_and_hsv_convert_both_ways() {
    assert_eq!(Hsv::from_hex("#A855F7").to_hex(), "#a855f7");
    assert_eq!(Hsv::from_hex("#ff0000").hue, 0.);
    assert_eq!(Hsv::from_hex("#00ff00").hue, 120.);
    assert_eq!(Hsv::from_hex("#000000").to_hex(), "#000000");
    assert_eq!(Hsv::from_hex("#ffffff").to_hex(), "#ffffff");
    assert_eq!(
        Hsv {
            hue: 0.,
            saturation: 1.,
            value: 1.
        }
        .to_hex(),
        "#ff0000"
    );
}

#[gpui_kit::test]
fn every_preset_is_listed_and_the_current_one_is_checked(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);

    for index in 0..PRESET_THEMES.len() {
        let selector: &'static str = Box::leak(format!("theme-preset-{index}").into_boxed_str());
        assert!(cx.debug_bounds(selector).is_some());
    }
    let check = cx.debug_bounds("theme-active-check").unwrap();
    let tile = cx.debug_bounds("theme-preset-0").unwrap();
    assert!(tile.contains(&check.center()));
}

#[gpui_kit::test]
fn choosing_a_preset_restyles_the_whole_app_and_moves_the_check(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);
    assert!(is_dark(cx));

    click(cx, "theme-preset-10");

    assert_eq!(
        read_colors(cx),
        (
            PRESET_THEMES[10].accent.to_string(),
            PRESET_THEMES[10].bg_base.to_string()
        )
    );
    assert!(!is_dark(cx));
    let check = cx.debug_bounds("theme-active-check").unwrap();
    let tile = cx.debug_bounds("theme-preset-10").unwrap();
    assert!(tile.contains(&check.center()));
}

#[gpui_kit::test]
fn a_complete_hex_color_applies_and_an_unfinished_one_waits(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);

    replace_text(cx, "theme-accent-input", "#ff00");
    assert_eq!(read_colors(cx).0, "#00FFFF");

    replace_text(cx, "theme-accent-input", "#ff0000");
    assert_eq!(read_colors(cx).0, "#ff0000");
    assert!(!is_shown(cx, "theme-active-check"));
}

#[gpui_kit::test]
fn a_preset_is_checked_whatever_the_case_of_the_typed_hex(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);

    replace_text(cx, "theme-accent-input", "#ffffff");

    let check = cx.debug_bounds("theme-active-check").unwrap();
    let tile = cx.debug_bounds("theme-preset-9").unwrap();
    assert!(tile.contains(&check.center()));
}

#[gpui_kit::test]
fn the_background_field_restyles_the_app_too(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);

    replace_text(cx, "theme-background-input", "#ffffff");

    assert_eq!(read_colors(cx).1, "#ffffff");
    assert!(!is_dark(cx));
}

#[gpui_kit::test]
fn characters_that_are_not_hex_digits_are_refused(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);

    click(cx, "theme-accent-input");
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("#ggg");
    draw(cx);

    assert_eq!(read_colors(cx).0, "#00FFFF");
    replace_text(cx, "theme-accent-input", "#0000000");
    assert_eq!(read_colors(cx).0, "#000000");
}

#[gpui_kit::test]
fn reset_returns_to_the_default_theme(cx: &mut TestAppContext) {
    let (sheet, cx) = open_tab(cx);
    click(cx, "theme-preset-10");
    sheet.update(cx, |sheet, _| {
        sheet
            .content_scroll
            .set_offset(point(px(0.), -sheet.content_scroll.max_offset().y))
    });
    draw(cx);

    click(cx, "theme-reset");

    assert_eq!(
        read_colors(cx),
        (
            DEFAULT_THEME.accent.to_string(),
            DEFAULT_THEME.bg_base.to_string()
        )
    );
    assert!(is_dark(cx));
}

#[gpui_kit::test]
fn a_swatch_opens_the_picker_and_a_second_click_or_an_outside_click_closes_it(
    cx: &mut TestAppContext,
) {
    let (_, cx) = open_tab(cx);
    assert!(!is_shown(cx, "color-picker"));

    click(cx, "theme-accent-swatch");
    assert!(is_shown(cx, "color-picker"));
    click(cx, "theme-accent-swatch");
    assert!(!is_shown(cx, "color-picker"));

    click(cx, "theme-accent-swatch");
    click(cx, "theme-preset-0");
    assert!(!is_shown(cx, "color-picker"));
}

#[gpui_kit::test]
fn pressing_the_picker_area_picks_a_color_and_a_drag_can_leave_it(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);
    click(cx, "theme-accent-swatch");
    let area = cx.debug_bounds("color-picker-area").unwrap();

    cx.simulate_mouse_down(area.center(), MouseButton::Left, Modifiers::default());
    assert_eq!(read_colors(cx).0, "#408080");

    cx.simulate_mouse_move(
        point(area.center().x + px(4.), area.center().y),
        MouseButton::Left,
        Modifiers::default(),
    );
    let outside = point(area.right() + px(80.), area.bottom() + px(80.));
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
    draw(cx);

    assert_eq!(read_colors(cx).0, "#000000");
}

#[gpui_kit::test]
fn pressing_the_hue_bar_changes_only_the_hue(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);
    click(cx, "theme-accent-swatch");
    let bar = cx.debug_bounds("color-picker-bar").unwrap();

    cx.simulate_mouse_down(
        point(bar.origin.x, bar.center().y),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_up(bar.center(), MouseButton::Left, Modifiers::default());

    assert_eq!(read_colors(cx).0, "#ff0000");
}

#[gpui_kit::test]
fn a_preset_is_written_to_the_theme_file_by_name(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);

    click(cx, "theme-preset-10");

    wait_until(cx, |cx| {
        theme_path(cx).exists() && read_file(cx).preset == "Daylight"
    });
}

#[gpui_kit::test]
fn a_typed_color_is_written_as_the_custom_theme(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);

    replace_text(cx, "theme-accent-input", "#ff0000");

    wait_until(cx, |cx| {
        theme_path(cx).exists() && read_file(cx).custom.accent == "#FF0000"
    });
    assert_eq!(read_file(cx).preset, "custom");
}

#[gpui_kit::test]
fn a_picker_drag_is_written_once_it_pauses(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);
    click(cx, "theme-accent-swatch");
    let area = cx.debug_bounds("color-picker-area").unwrap();

    cx.simulate_mouse_down(area.center(), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert!(!theme_path(cx).exists());

    cx.executor().advance_clock(super::PICKER_SAVE_DELAY);
    wait_until(cx, |cx| theme_path(cx).exists());
    assert_eq!(read_file(cx).custom.accent, "#408080");
}
