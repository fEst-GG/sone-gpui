use gpui_kit::base::Root;
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use sone_services::overlay::OverlayStatus;
use tokio::sync::mpsc::unbounded_channel;

use super::validate::{check_host, check_port};
use super::OverlayTab;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::collection::test_support::{open_library, wait_until};
use crate::overlay::Overlay;
use crate::playback::Player;
use crate::settings::AppSettings;
use crate::settings_sheet::tests::{click, draw};
use crate::settings_sheet::{SettingsSheet, TabId, TabView};

struct Fixture {
    sheet: Entity<SettingsSheet>,
    overlay: Entity<Overlay>,
}

fn open_tab(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| {
        AppState::global(cx)
            .settings_file
            .update(|settings| settings.overlay_port = 0)
            .unwrap()
    });
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let (_, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    cx.update(|cx| Overlay::init(player.clone(), cx));
    let overlay = cx.update(|cx| Overlay::global(cx));
    let sheet = cx.new(|cx| SettingsSheet::new(TabId::Overlay, player, cx));
    let view = sheet.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    draw(cx);
    (Fixture { sheet, overlay }, cx)
}

fn read_tab(fixture: &Fixture, cx: &mut VisualTestContext) -> Entity<OverlayTab> {
    fixture
        .sheet
        .read_with(cx, |sheet, _| match &sheet.tab_view {
            TabView::Overlay(tab) => tab.clone(),
            _ => panic!("the overlay tab is not open"),
        })
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

fn enter_port(fixture: &Fixture, text: &'static str, cx: &mut VisualTestContext) {
    let tab = read_tab(fixture, cx);
    let input = tab.read_with(cx, |tab, _| tab.port.clone().unwrap());
    cx.update(|window, cx| input.update(cx, |input, cx| input.set_value(text, window, cx)));
    click(cx, "overlay-port-apply");
}

fn read_stored_port(cx: &mut VisualTestContext) -> u16 {
    cx.update(|_, cx| {
        AppState::global(cx)
            .settings_file
            .load()
            .unwrap()
            .overlay_port
    })
}

#[test]
fn the_fields_accept_only_usable_values() {
    assert_eq!(check_host(" 0.0.0.0 "), Ok("0.0.0.0".to_string()));
    assert_eq!(check_host("[::1]"), Ok("[::1]".to_string()));
    assert_eq!(check_host("::1"), Ok("::1".to_string()));
    assert_eq!(check_host(" "), Err("Host cannot be empty"));
    assert_eq!(check_host("example.com"), Err("Invalid host address"));
    assert_eq!(check_port("5578"), Ok(5578));
    assert_eq!(check_port("1024"), Ok(1024));
    for text in ["1023", "65536", "", "port"] {
        assert_eq!(check_port(text), Err("Port must be between 1024 and 65535"));
    }
}

#[gpui_kit::test]
fn the_switch_starts_the_server_and_shows_its_url(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx);
    assert!(!is_shown(cx, "overlay-url"));
    assert!(is_shown(cx, "overlay-banner"));

    click(cx, "overlay-switch");

    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("overlay-url").is_some()
    });
    let status = fixture
        .overlay
        .read_with(cx, |overlay, _| overlay.status().clone());
    assert!(matches!(status, OverlayStatus::Running { .. }));
    assert!(is_shown(cx, "overlay-copy"));

    click(cx, "overlay-switch");

    wait_until(cx, |cx| !is_shown(cx, "overlay-url"));
}

#[gpui_kit::test]
fn an_invalid_port_shows_an_error_and_is_not_stored(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx);

    enter_port(&fixture, "80", cx);

    assert!(is_shown(cx, "overlay-port-error"));
    assert_eq!(read_stored_port(cx), 0);

    enter_port(&fixture, "6000", cx);

    assert!(!is_shown(cx, "overlay-port-error"));
    wait_until(cx, |cx| read_stored_port(cx) == 6000);
}
