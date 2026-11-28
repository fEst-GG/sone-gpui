use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::Root;
use gpui_kit::{px, size, AppContext, Entity, TestAppContext, VisualTestContext};

use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::collection::test_support::{open_library, wait_until};
use crate::logs::LogSettings;
use crate::lyrics::test_support::seed_cached_lyrics;
use crate::playback::Player;
use crate::settings::AppSettings;
use crate::settings_sheet::tests::{click, draw};
use crate::settings_sheet::{RefreshRequested, SettingsHost, SettingsSheet, TabId};

struct TestDir(#[allow(dead_code)] tempfile::TempDir);

impl gpui_kit::Global for TestDir {}

fn open_tab(cx: &mut TestAppContext) -> (Entity<SettingsSheet>, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| {
        apply_theme(DEFAULT_THEME, cx);
        let dir = tempfile::tempdir().unwrap();
        LogSettings::new(dir.path()).init(cx);
        cx.set_global(TestDir(dir));
    });
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    let sheet = cx.new(|cx| SettingsSheet::new(TabId::Utilities, player, cx));
    let view = sheet.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(size(px(1200.), px(900.)));
    draw(cx);
    (sheet, cx)
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

fn read_toggle(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| LogSettings::get(cx).unwrap().is_enabled())
}

#[gpui_kit::test]
fn logging_starts_on_and_the_switch_writes_the_toggle_file(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);
    assert!(is_shown(cx, "open-log-folder"));

    click(cx, "write-logs-switch");

    assert!(!read_toggle(cx));
    assert!(!is_shown(cx, "open-log-folder"));

    click(cx, "write-logs-switch");

    assert!(read_toggle(cx));
    assert!(is_shown(cx, "open-log-folder"));
}

#[gpui_kit::test]
fn refreshing_clears_the_caches_and_asks_the_page_to_reload(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);
    let image_cache = cx.update(|_, cx| AppState::global(cx).image_cache.clone());
    image_cache
        .write("https://example/a.jpg", b"image", 1)
        .unwrap();
    let chain = cx.update(|_, cx| seed_cached_lyrics(cx));
    wait_until(cx, |_| chain.read_cached(1, Default::default()).is_some());
    let requests = Rc::new(Cell::new(0));
    let counter = requests.clone();
    cx.update(|_, cx| {
        cx.subscribe(
            &SettingsHost::global(cx),
            move |_, _: &RefreshRequested, _| counter.set(counter.get() + 1),
        )
        .detach()
    });

    click(cx, "refresh-app-button");

    wait_until(cx, |_| requests.get() == 1);
    assert!(image_cache.read("https://example/a.jpg", 2).is_none());
    assert!(chain.read_cached(1, Default::default()).is_none());
}

#[gpui_kit::test]
fn the_utility_buttons_are_outlined_and_sized_like_react(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx);

    let heights = ["open-log-folder", "refresh-app-button"]
        .map(|selector| f32::from(cx.debug_bounds(selector).unwrap().size.height));

    assert_eq!(heights, [34., 26.]);
}

#[test]
fn a_path_is_encoded_for_a_file_url() {
    assert_eq!(
        super::encode_path(std::path::Path::new("/home/a b/c#d%/logs")),
        "/home/a%20b/c%23d%25/logs"
    );
}
