use gpui_kit::{TestAppContext, VisualTestContext};
use serde_json::json;

use super::report_tests::watch_reports;
use super::scrobble::{ConnectionStep, Scrobbler};
use super::scrobble_tests::{open_scrobbling, read_connection, serve};
use super::setter_tests::{open, read_stored};
use crate::collection::test_support::wait_until;

#[gpui_kit::test]
fn a_valid_listenbrainz_token_is_saved_with_the_account_name(cx: &mut TestAppContext) {
    let (fixture, server, sink, cx) = open_scrobbling(cx);
    serve(
        &server,
        "GET",
        "/listenbrainz/1/validate-token",
        json!({ "valid": true, "user_name": "brainy" }),
    );

    fixture.settings.update(cx, |settings, cx| {
        settings.connect_listenbrainz("  secret  ", cx)
    });
    wait_until(cx, |_| {
        sink.labels
            .borrow()
            .contains(&"add scrobbler listenbrainz".to_string())
    });

    let credentials = read_stored(cx).scrobble.listenbrainz.unwrap();
    assert_eq!(
        (credentials.token.as_str(), credentials.username.as_str()),
        ("secret", "brainy")
    );
    let requests = server.requests_to("GET", "/validate-token");
    assert_eq!(requests.len(), 1);
}

#[gpui_kit::test]
fn an_invalid_listenbrainz_token_stores_nothing(cx: &mut TestAppContext) {
    let (fixture, server, sink, cx) = open_scrobbling(cx);
    serve(
        &server,
        "GET",
        "/listenbrainz/1/validate-token",
        json!({ "valid": false, "message": "Invalid authorization token." }),
    );

    fixture.settings.update(cx, |settings, cx| {
        settings.connect_listenbrainz("wrong", cx)
    });
    wait_until(cx, |cx| {
        read_connection(&fixture, Scrobbler::ListenBrainz, cx)
            .error
            .is_some()
    });

    let connection = read_connection(&fixture, Scrobbler::ListenBrainz, cx);
    assert_eq!(connection.step, ConnectionStep::Idle);
    assert!(connection
        .error
        .unwrap()
        .contains("Invalid authorization token"));
    assert!(read_stored(cx).scrobble.listenbrainz.is_none());
    assert!(sink.take().is_empty());
}

#[gpui_kit::test]
fn a_blocked_proxy_fails_the_connection_without_a_request(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let sink = watch_reports(&fixture, cx);

    fixture.settings.update(cx, |settings, cx| {
        settings.connect_listenbrainz("secret", cx)
    });
    wait_until(cx, |cx| {
        read_connection(&fixture, Scrobbler::ListenBrainz, cx)
            .error
            .is_some()
    });

    let error = read_connection(&fixture, Scrobbler::ListenBrainz, cx)
        .error
        .unwrap();
    assert!(error.contains("Proxy blocked"), "{error}");
    assert!(read_stored_credentials_are_empty(cx));
    assert!(sink.take().is_empty());
}

fn read_stored_credentials_are_empty(cx: &mut VisualTestContext) -> bool {
    read_stored(cx).scrobble.listenbrainz.is_none()
}
