use gpui_kit::base::Root;
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use sone_services::mcp::McpStatus;
use tokio::sync::mpsc::unbounded_channel;

use super::{format_client_config, mask_url, McpTab};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::collection::test_support::{open_library, wait_until};
use crate::mcp::McpHost;
use crate::playback::Player;
use crate::settings::AppSettings;
use crate::settings_sheet::tests::{click, draw};
use crate::settings_sheet::{SettingsSheet, TabId, TabView};

const URL: &str = "http://127.0.0.1:5577/0123456789abcdef0123456789abcdef/mcp";

struct Fixture {
    sheet: Entity<SettingsSheet>,
    host: Entity<McpHost>,
}

fn open_tab(
    cx: &mut TestAppContext,
    port: u16,
    is_enabled: bool,
) -> (Fixture, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| {
        AppState::global(cx)
            .settings_file
            .update(|settings| {
                settings.mcp_port = port;
                settings.mcp_enabled = is_enabled;
            })
            .unwrap()
    });
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let (_, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    cx.update(|cx| McpHost::init(player.clone(), cx));
    let host = cx.update(|cx| McpHost::global(cx));
    let sheet = cx.new(|cx| SettingsSheet::new(TabId::Mcp, player, cx));
    let view = sheet.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    draw(cx);
    (Fixture { sheet, host }, cx)
}

fn read_tab(fixture: &Fixture, cx: &mut VisualTestContext) -> Entity<McpTab> {
    fixture
        .sheet
        .read_with(cx, |sheet, _| match &sheet.tab_view {
            TabView::Mcp(tab) => tab.clone(),
            _ => panic!("the MCP tab is not open"),
        })
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

fn read_url(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<String> {
    fixture.host.read_with(cx, |host, _| match host.status() {
        McpStatus::Running { url } => Some(url.clone()),
        _ => None,
    })
}

fn read_clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

#[test]
fn the_url_and_the_client_config_hide_the_token_until_revealed() {
    let masked_url = format!("http://127.0.0.1:5577/{}/mcp", "•".repeat(32));
    assert_eq!(mask_url(URL, false), masked_url);
    assert_eq!(mask_url(URL, true), URL);
    let config: serde_json::Value = serde_json::from_str(&format_client_config(URL)).unwrap();
    let expectation =
        serde_json::json!({ "mcpServers": { "sone": { "type": "http", "url": URL } } });
    assert_eq!(config, expectation);
}

#[gpui_kit::test]
fn the_switch_starts_the_server_and_the_details_copy_the_real_url(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, 0, false);
    assert!(is_shown(cx, "mcp-hint"));
    assert!(!is_shown(cx, "mcp-url"));

    click(cx, "mcp-switch");
    wait_until(cx, |cx| is_shown(cx, "mcp-url"));

    let url = read_url(&fixture, cx).unwrap();
    click(cx, "mcp-copy-url");
    assert_eq!(read_clipboard(cx), Some(url.clone()));
    click(cx, "mcp-copy-config");
    assert_eq!(read_clipboard(cx), Some(format_client_config(&url)));
    let tab = read_tab(&fixture, cx);
    assert!(!tab.read_with(cx, |tab, _| tab.is_token_shown));
    click(cx, "mcp-reveal");
    assert!(tab.read_with(cx, |tab, _| tab.is_token_shown));

    click(cx, "mcp-switch");
    wait_until(cx, |cx| !is_shown(cx, "mcp-url"));
    assert_eq!(read_url(&fixture, cx), None);
}

#[gpui_kit::test]
fn regenerating_asks_first_and_then_swaps_the_token(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, 0, true);
    wait_until(cx, |cx| is_shown(cx, "mcp-regenerate"));
    let old_url = read_url(&fixture, cx).unwrap();

    click(cx, "mcp-regenerate");
    assert!(is_shown(cx, "mcp-regenerate-panel"));
    click(cx, "confirm-prompt-cancel");
    assert!(!is_shown(cx, "mcp-regenerate-panel"));
    assert_eq!(read_url(&fixture, cx), Some(old_url.clone()));

    click(cx, "mcp-regenerate");
    click(cx, "confirm-prompt-confirm");
    wait_until(cx, |cx| {
        read_url(&fixture, cx).is_some_and(|url| url != old_url)
    });
    assert!(!is_shown(cx, "mcp-regenerate-error"));
}

#[gpui_kit::test]
fn a_busy_port_shows_the_server_error(cx: &mut TestAppContext) {
    let blocker = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = blocker.local_addr().unwrap().port();
    let (_fixture, cx) = open_tab(cx, port, true);

    wait_until(cx, |cx| is_shown(cx, "mcp-error"));

    assert!(is_shown(cx, "mcp-banner"));
    assert!(!is_shown(cx, "mcp-url"));
}
