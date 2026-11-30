use gpui_kit::{TestAppContext, VisualTestContext};
use serde_json::json;
use sone_services::mcp::McpStatus;

use super::{connect, connect_on, is_reachable, open_unwritable, post, read_status, wait_for_url};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;

fn find_token(url: &str) -> String {
    url.split('/').nth(3).unwrap().to_string()
}

fn find_free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

#[gpui_kit::test]
fn enabling_creates_a_token_and_stores_it(cx: &mut TestAppContext) {
    let (fixture, _server, cx) = connect(cx);

    let url = wait_for_url(&fixture, cx);

    let token = find_token(&url);
    assert_eq!(token.len(), 32);
    assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(url.starts_with("http://127.0.0.1:"));
    wait_until(cx, |cx| {
        fixture
            .settings
            .read_with(cx, |settings, _| settings.get().mcp_token == token)
    });
}

#[gpui_kit::test]
fn the_app_answers_initialize_and_lists_every_tool(cx: &mut TestAppContext) {
    let (fixture, _server, cx) = connect(cx);
    let url = wait_for_url(&fixture, cx);

    let initialize_request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {} },
    });
    let (status, body) = post(&url, &initialize_request, cx);
    assert_eq!(status, 200);
    assert!(
        body.contains("\"protocolVersion\":\"2025-06-18\""),
        "{body}"
    );

    let list_request = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" });
    let (_, body) = post(&url, &list_request, cx);
    let reply: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(reply["result"]["tools"].as_array().unwrap().len(), 34);
}

#[gpui_kit::test]
fn disabling_closes_the_port(cx: &mut TestAppContext) {
    let (fixture, _server, cx) = connect(cx);
    let url = wait_for_url(&fixture, cx);
    assert!(is_reachable(&url));

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_mcp_enabled(false, cx));
    wait_until(cx, |cx| read_status(&fixture, cx) == McpStatus::Stopped);

    assert!(!is_reachable(&url));
}

#[gpui_kit::test]
fn regenerating_retires_the_old_token_and_stores_the_new_one(cx: &mut TestAppContext) {
    let (fixture, _server, cx) = connect_on(cx, find_free_port());
    let old_url = wait_for_url(&fixture, cx);
    let ping_request = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });

    fixture
        .host
        .update(cx, |host, cx| host.regenerate_token(cx));
    wait_until(
        cx,
        |cx| matches!(read_status(&fixture, cx), McpStatus::Running { url } if url != old_url),
    );

    let new_url = wait_for_url(&fixture, cx);
    assert_eq!(post(&new_url, &ping_request, cx).0, 200);
    assert_eq!(post(&old_url, &ping_request, cx).0, 404);
    let token = find_token(&new_url);
    wait_until(cx, |cx| {
        fixture
            .settings
            .read_with(cx, |settings, _| settings.get().mcp_token == token)
    });
    assert_eq!(
        fixture
            .host
            .read_with(cx, |host, _| host.regeneration_error().map(str::to_string)),
        None
    );
}

#[gpui_kit::test]
fn a_token_that_cannot_be_saved_keeps_the_old_one_revoked(cx: &mut TestAppContext) {
    let (fixture, _server, cx) = connect_on(cx, find_free_port());
    let old_url = wait_for_url(&fixture, cx);
    wait_until(cx, |cx| {
        fixture
            .settings
            .read_with(cx, |settings, _| !settings.get().mcp_token.is_empty())
    });
    let path = cx.update(|_, cx| AppState::global(cx).settings_file.path().to_path_buf());
    std::fs::write(path, b"SONE\x01 foreign").unwrap();

    fixture
        .host
        .update(cx, |host, cx| host.regenerate_token(cx));

    let read_error = |cx: &mut VisualTestContext| {
        fixture
            .host
            .read_with(cx, |host, _| host.regeneration_error().map(str::to_string))
    };
    wait_until(cx, |cx| read_error(cx).is_some());
    let error = read_error(cx).unwrap();
    assert!(
        error.starts_with("The new token could not be saved"),
        "{error}"
    );
    assert!(error.contains("old token works again"), "{error}");
    wait_until(
        cx,
        |cx| matches!(read_status(&fixture, cx), McpStatus::Running { url } if url != old_url),
    );
    let new_url = wait_for_url(&fixture, cx);
    let ping_request = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    assert_eq!(post(&new_url, &ping_request, cx).0, 200);
    assert_eq!(post(&old_url, &ping_request, cx).0, 404);
}

#[gpui_kit::test]
fn a_first_token_that_cannot_be_saved_still_serves_and_says_so(cx: &mut TestAppContext) {
    let (fixture, cx) = open_unwritable(cx);

    let url = wait_for_url(&fixture, cx);

    wait_until(cx, |cx| {
        fixture
            .host
            .read_with(cx, |host, _| host.regeneration_error().is_some())
    });
    let ping_request = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    assert_eq!(post(&url, &ping_request, cx).0, 200);
}
