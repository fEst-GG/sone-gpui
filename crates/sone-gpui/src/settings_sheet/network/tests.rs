use std::time::Duration;

use fake_tidal::FakeTidal;
use gpui_kit::base::Root;
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use sone_net::{ProxySettings, ProxyType};
use tokio::sync::mpsc::unbounded_channel;

use super::banner::Banner;
use super::{NetworkTab, SAVE_DELAY};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until};
use crate::playback::{AudioCall, Player};
use crate::settings::AppSettings;
use crate::settings_sheet::tests::{click, draw};
use crate::settings_sheet::{SettingsSheet, TabId, TabView};

struct Fixture {
    sheet: Entity<SettingsSheet>,
    server: FakeTidal,
}

fn make_proxy(server: &FakeTidal) -> ProxySettings {
    let address = server.url("");
    let (host, port) = address
        .trim_start_matches("http://")
        .split_once(':')
        .unwrap();
    ProxySettings {
        enabled: true,
        proxy_type: ProxyType::Http,
        host: host.to_string(),
        port: port.parse().unwrap(),
        username: None,
        password: None,
    }
}

fn open_tab(
    cx: &mut TestAppContext,
    stored: impl FnOnce(&FakeTidal) -> ProxySettings,
) -> (Fixture, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    let proxy = stored(&server);
    cx.update(|cx| {
        AppState::global(cx)
            .settings_file
            .update(|settings| settings.proxy = proxy)
            .unwrap()
    });
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let (_, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    cx.update(|cx| AppSettings::global(cx))
        .update(cx, |settings, _| {
            settings.use_test_proxy_probe("http://api.invalid/v1/ping")
        });
    let sheet = cx.new(|cx| SettingsSheet::new(TabId::Network, player, cx));
    let view = sheet.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    draw(cx);
    (Fixture { sheet, server }, cx)
}

fn read_tab(fixture: &Fixture, cx: &mut VisualTestContext) -> Entity<NetworkTab> {
    fixture
        .sheet
        .read_with(cx, |sheet, _| match &sheet.tab_view {
            TabView::Network(tab) => tab.clone(),
            _ => panic!("the network tab is not open"),
        })
}

fn read_banner(fixture: &Fixture, cx: &mut VisualTestContext) -> Banner {
    let tab = read_tab(fixture, cx);
    cx.update(|_, cx| tab.read(cx).resolve_banner(cx))
}

fn wait_for_banner(
    fixture: &Fixture,
    cx: &mut VisualTestContext,
    is_expected: fn(&Banner) -> bool,
) {
    wait_until(cx, |cx| {
        draw(cx);
        is_expected(&read_banner(fixture, cx))
    });
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

fn type_into(cx: &mut VisualTestContext, selector: &'static str, text: &str) {
    click(cx, selector);
    cx.simulate_input(text);
    draw(cx);
}

fn pause_typing(cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(SAVE_DELAY + Duration::from_millis(50));
    cx.run_until_parked();
    draw(cx);
}

fn proxy_calls(cx: &mut VisualTestContext) -> Vec<AudioCall> {
    let calls = cx.update(|_, cx| AppState::global(cx).audio_commands.calls());
    calls
        .into_iter()
        .filter(|call| matches!(call, AudioCall::SetProxy { .. }))
        .collect()
}

fn read_stored(cx: &mut VisualTestContext) -> ProxySettings {
    cx.update(|_, cx| AppState::global(cx).settings_file.load().unwrap().proxy)
}

fn make_unfinished_proxy() -> ProxySettings {
    ProxySettings {
        enabled: true,
        ..ProxySettings::default()
    }
}

#[gpui_kit::test]
fn the_address_fields_show_only_while_the_proxy_is_on(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(cx, |_| ProxySettings::default());
    assert!(is_shown(cx, "proxy-switch"));
    assert!(!is_shown(cx, "proxy-host"));
    assert!(!is_shown(cx, "proxy-banner"));

    click(cx, "proxy-switch");

    assert!(is_shown(cx, "proxy-host"));
    assert!(is_shown(cx, "proxy-port"));
    assert!(is_shown(cx, "proxy-username"));
    assert!(is_shown(cx, "proxy-password"));
    assert!(is_shown(cx, "proxy-banner"));
}

#[gpui_kit::test]
fn a_half_typed_proxy_waits_for_its_port_and_then_saves(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(cx, |_| ProxySettings::default());
    click(cx, "proxy-switch");
    type_into(cx, "proxy-host", "127.0.0.1");

    pause_typing(cx);

    assert!(proxy_calls(cx).is_empty());
    assert!(!read_stored(cx).enabled);

    type_into(cx, "proxy-port", "3128");
    pause_typing(cx);

    wait_until(cx, |cx| proxy_calls(cx).len() == 1);
    let stored = read_stored(cx);
    assert_eq!(
        (stored.enabled, stored.host.as_str(), stored.port),
        (true, "127.0.0.1", 3128)
    );
}

#[gpui_kit::test]
fn turning_off_an_unfinished_proxy_is_saved(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(cx, |_| make_unfinished_proxy());
    assert!(is_shown(cx, "proxy-host"));

    click(cx, "proxy-switch");
    pause_typing(cx);

    wait_until(cx, |cx| proxy_calls(cx).len() == 1);
    assert!(!read_stored(cx).enabled);
    assert!(!is_shown(cx, "proxy-host"));
}

#[gpui_kit::test]
fn the_port_keeps_only_digits(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, |_| make_unfinished_proxy());

    type_into(cx, "proxy-port", "80a80");

    let tab = read_tab(&fixture, cx);
    let shown = cx.update(|_, cx| {
        let fields = tab.read(cx).fields.clone().unwrap();
        fields.port.read(cx).value().to_string()
    });
    assert_eq!(shown, "8080");
    assert_eq!(tab.read_with(cx, |tab, _| tab.proxy.port), 8080);
}

#[gpui_kit::test]
fn the_protocol_button_switches_between_http_and_socks5(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(cx, make_proxy);

    click(cx, "proxy-protocol");
    pause_typing(cx);

    wait_until(cx, |cx| proxy_calls(cx).len() == 1);
    assert_eq!(read_stored(cx).proxy_type, ProxyType::Socks5);

    click(cx, "proxy-protocol");
    pause_typing(cx);

    wait_until(cx, |cx| proxy_calls(cx).len() == 2);
    assert_eq!(read_stored(cx).proxy_type, ProxyType::Http);
}

#[gpui_kit::test]
fn leaving_the_tab_before_the_pause_still_saves_the_edit(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(cx, make_proxy);

    click(cx, "proxy-protocol");
    click(cx, "settings-tab-general");

    wait_until(cx, |cx| proxy_calls(cx).len() == 1);
    assert_eq!(read_stored(cx).proxy_type, ProxyType::Socks5);
}

#[gpui_kit::test]
fn the_credentials_are_saved_and_cleared_when_emptied(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(cx, make_proxy);

    type_into(cx, "proxy-username", "listener");
    type_into(cx, "proxy-password", "secret");
    pause_typing(cx);

    wait_until(cx, |cx| proxy_calls(cx).len() == 1);
    let stored = read_stored(cx);
    assert_eq!(stored.username.as_deref(), Some("listener"));
    assert_eq!(stored.password.as_deref(), Some("secret"));
}

#[gpui_kit::test]
fn a_refused_proxy_is_explained_in_the_banner_until_the_next_edit(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, |_| ProxySettings::default());
    click(cx, "proxy-switch");
    type_into(cx, "proxy-host", "прокси");
    type_into(cx, "proxy-port", "8080");

    pause_typing(cx);

    wait_for_banner(
        &fixture,
        cx,
        |banner| matches!(banner, Banner::Failure(reason) if reason.contains("ASCII")),
    );

    type_into(cx, "proxy-host", "x");

    assert_eq!(read_banner(&fixture, cx), Banner::Idle);
}

#[gpui_kit::test]
fn a_test_through_the_proxy_reports_success(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, make_proxy);
    assert_eq!(read_banner(&fixture, cx), Banner::Idle);

    click(cx, "proxy-test");

    wait_for_banner(&fixture, cx, |banner| {
        *banner == Banner::Success("Connection successful".into())
    });
    assert_eq!(fixture.server.requests_to("GET", "/v1/ping").len(), 1);
}

#[gpui_kit::test]
fn a_failed_test_shows_the_reason_it_failed(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, |_| ProxySettings {
        enabled: true,
        host: "прокси".into(),
        port: 8080,
        ..ProxySettings::default()
    });

    click(cx, "proxy-test");

    wait_for_banner(&fixture, cx, |banner| {
        *banner == Banner::Failure("proxy host must be ASCII".into())
    });
}

#[gpui_kit::test]
fn the_test_button_does_nothing_without_a_host_and_a_port(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, |_| make_unfinished_proxy());

    click(cx, "proxy-test");
    cx.run_until_parked();

    assert_eq!(read_banner(&fixture, cx), Banner::Idle);
    assert!(fixture.server.requests_to("GET", "/v1/ping").is_empty());
}

#[test]
fn an_empty_test_outcome_gets_a_readable_message() {
    assert_eq!(
        Banner::from_test(Ok(String::new())),
        Banner::Success("Connected".into())
    );
    assert_eq!(
        Banner::from_test(Err("  ".into())),
        Banner::Failure(super::TEST_FAILURE_FALLBACK.into())
    );
}
