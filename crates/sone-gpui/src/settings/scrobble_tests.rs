use fake_tidal::{FakeTidal, Fault};
use gpui_kit::{TestAppContext, VisualTestContext};
use serde_json::json;

use super::report_tests::watch_reports;
use super::scrobble::{ConnectionStep, Scrobbler, ScrobblerEndpoints};
use super::setter_tests::{open_connected, read_stored, Fixture};
use crate::collection::test_support::wait_until;
use crate::reports::AudioscrobblerEndpoint;

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

pub(crate) fn make_endpoints(server: &FakeTidal) -> ScrobblerEndpoints {
    let make_endpoint = |name: &'static str| AudioscrobblerEndpoint {
        name,
        api_url: leak(server.url("/media/audioscrobbler/")),
        auth_url: leak(server.url("/browser/")),
        key_a: "key".into(),
        key_b: "secret".into(),
    };
    ScrobblerEndpoints {
        lastfm: Some(make_endpoint("lastfm")),
        librefm: Some(make_endpoint("librefm")),
        validation_url: server.url("/auth/listenbrainz"),
    }
}

pub(crate) fn serve(server: &FakeTidal, method: &str, path_part: &str, body: serde_json::Value) {
    server.fail_next(method, path_part, Fault::Status(200, body.to_string()));
}

pub(super) fn open_scrobbling(
    cx: &mut TestAppContext,
) -> (
    Fixture,
    FakeTidal,
    crate::reports::test_support::RecordingSink,
    &mut VisualTestContext,
) {
    let (fixture, server, cx) = open_connected(cx);
    let endpoints = make_endpoints(&server);
    fixture.settings.update(cx, |settings, _| {
        settings.scrobbler_state.endpoints = endpoints
    });
    let sink = watch_reports(&fixture, cx);
    (fixture, server, sink, cx)
}

pub(super) fn read_connection(
    fixture: &Fixture,
    scrobbler: Scrobbler,
    cx: &mut VisualTestContext,
) -> super::scrobble::Connection {
    fixture.settings.read_with(cx, |settings, _| {
        settings.scrobbler_connection(scrobbler).clone()
    })
}

#[gpui_kit::test]
fn last_fm_opens_the_browser_and_saves_the_session_once_authorized(cx: &mut TestAppContext) {
    let (fixture, server, sink, cx) = open_scrobbling(cx);
    serve(
        &server,
        "GET",
        "/audioscrobbler/",
        json!({ "token": "request-token" }),
    );

    fixture.settings.update(cx, |settings, cx| {
        settings.start_scrobbler_connection(Scrobbler::Lastfm, cx)
    });
    assert_eq!(
        read_connection(&fixture, Scrobbler::Lastfm, cx).step,
        ConnectionStep::Waiting
    );
    wait_until(cx, |cx| {
        read_connection(&fixture, Scrobbler::Lastfm, cx).step != ConnectionStep::Waiting
    });

    assert_eq!(
        read_connection(&fixture, Scrobbler::Lastfm, cx).step,
        ConnectionStep::Authorized {
            token: "request-token".into()
        }
    );
    assert_eq!(
        cx.opened_url(),
        Some(server.url("/browser/?api_key=key&token=request-token"))
    );
    assert!(read_stored(cx).scrobble.lastfm.is_none());

    serve(
        &server,
        "POST",
        "/audioscrobbler/",
        json!({ "session": { "name": "listener", "key": "session-key" } }),
    );
    fixture.settings.update(cx, |settings, cx| {
        settings.finish_scrobbler_connection(Scrobbler::Lastfm, cx)
    });
    wait_until(cx, |_| {
        sink.labels
            .borrow()
            .contains(&"add scrobbler lastfm".to_string())
    });

    let credentials = read_stored(cx).scrobble.lastfm.unwrap();
    assert_eq!(
        (
            credentials.session_key.as_str(),
            credentials.username.as_str()
        ),
        ("session-key", "listener")
    );
    assert_eq!(
        read_connection(&fixture, Scrobbler::Lastfm, cx).step,
        ConnectionStep::Idle
    );
    wait_until(cx, |_| {
        sink.labels
            .borrow()
            .contains(&"list scrobblers".to_string())
    });
}

#[gpui_kit::test]
fn a_failed_token_request_returns_to_idle_with_the_error(cx: &mut TestAppContext) {
    let (fixture, server, sink, cx) = open_scrobbling(cx);
    serve(
        &server,
        "GET",
        "/audioscrobbler/",
        json!({ "error": 10, "message": "Invalid API key" }),
    );

    fixture.settings.update(cx, |settings, cx| {
        settings.start_scrobbler_connection(Scrobbler::Librefm, cx)
    });
    wait_until(cx, |cx| {
        read_connection(&fixture, Scrobbler::Librefm, cx).step == ConnectionStep::Idle
            && read_connection(&fixture, Scrobbler::Librefm, cx)
                .error
                .is_some()
    });

    let error = read_connection(&fixture, Scrobbler::Librefm, cx)
        .error
        .unwrap();
    assert!(error.contains("Invalid API key"), "{error}");
    assert_eq!(cx.opened_url(), None);
    assert!(sink.take().is_empty());
}

#[gpui_kit::test]
fn a_refused_session_keeps_the_authorization_step_and_stores_nothing(cx: &mut TestAppContext) {
    let (fixture, server, sink, cx) = open_scrobbling(cx);
    serve(
        &server,
        "GET",
        "/audioscrobbler/",
        json!({ "token": "request-token" }),
    );
    fixture.settings.update(cx, |settings, cx| {
        settings.start_scrobbler_connection(Scrobbler::Lastfm, cx)
    });
    wait_until(cx, |cx| {
        matches!(
            read_connection(&fixture, Scrobbler::Lastfm, cx).step,
            ConnectionStep::Authorized { .. }
        )
    });
    serve(
        &server,
        "POST",
        "/audioscrobbler/",
        json!({ "error": 14, "message": "Unauthorized Token" }),
    );

    fixture.settings.update(cx, |settings, cx| {
        settings.finish_scrobbler_connection(Scrobbler::Lastfm, cx)
    });
    wait_until(cx, |cx| {
        read_connection(&fixture, Scrobbler::Lastfm, cx)
            .error
            .is_some()
    });

    let connection = read_connection(&fixture, Scrobbler::Lastfm, cx);
    assert!(connection.error.unwrap().contains("Unauthorized Token"));
    assert!(matches!(connection.step, ConnectionStep::Authorized { .. }));
    assert!(read_stored(cx).scrobble.lastfm.is_none());
    assert!(sink.take().is_empty());
}

#[gpui_kit::test]
fn a_build_without_keys_cannot_connect(cx: &mut TestAppContext) {
    let (fixture, _server, sink, cx) = open_scrobbling(cx);
    fixture.settings.update(cx, |settings, _| {
        settings.scrobbler_state.endpoints.lastfm = None
    });

    fixture.settings.update(cx, |settings, cx| {
        settings.start_scrobbler_connection(Scrobbler::Lastfm, cx)
    });

    let connection = read_connection(&fixture, Scrobbler::Lastfm, cx);
    assert_eq!(connection.step, ConnectionStep::Idle);
    assert_eq!(connection.error.as_deref(), Some("Last.fm not configured"));
    assert!(sink.take().is_empty());
}

#[gpui_kit::test]
fn disconnecting_forgets_the_account_and_removes_the_provider(cx: &mut TestAppContext) {
    let (fixture, _server, sink, cx) = open_scrobbling(cx);
    cx.update(|_, cx| {
        crate::backend::AppState::global(cx)
            .settings_file
            .update(|stored| {
                stored.scrobble.librefm = Some(tidal_client::settings::LastfmCredentials {
                    session_key: "key".into(),
                    username: "listener".into(),
                })
            })
            .unwrap();
    });

    fixture.settings.update(cx, |settings, cx| {
        settings.disconnect_scrobbler(Scrobbler::Librefm, cx)
    });
    wait_until(cx, |_| {
        sink.labels
            .borrow()
            .contains(&"remove scrobbler librefm".to_string())
    });

    assert!(read_stored(cx).scrobble.librefm.is_none());
}

#[gpui_kit::test]
fn a_second_connect_while_one_is_pending_asks_for_no_second_token(cx: &mut TestAppContext) {
    let (fixture, server, _sink, cx) = open_scrobbling(cx);
    serve(
        &server,
        "GET",
        "/audioscrobbler/",
        json!({ "token": "request-token" }),
    );

    fixture.settings.update(cx, |settings, cx| {
        settings.start_scrobbler_connection(Scrobbler::Lastfm, cx);
        settings.start_scrobbler_connection(Scrobbler::Lastfm, cx);
    });
    wait_until(cx, |cx| {
        matches!(
            read_connection(&fixture, Scrobbler::Lastfm, cx).step,
            ConnectionStep::Authorized { .. }
        )
    });

    assert_eq!(server.requests_to("GET", "/audioscrobbler/").len(), 1);
}

#[gpui_kit::test]
fn a_session_that_arrives_after_a_disconnect_is_dropped(cx: &mut TestAppContext) {
    let (fixture, server, sink, cx) = open_scrobbling(cx);
    serve(
        &server,
        "GET",
        "/audioscrobbler/",
        json!({ "token": "request-token" }),
    );
    fixture.settings.update(cx, |settings, cx| {
        settings.start_scrobbler_connection(Scrobbler::Lastfm, cx)
    });
    wait_until(cx, |cx| {
        matches!(
            read_connection(&fixture, Scrobbler::Lastfm, cx).step,
            ConnectionStep::Authorized { .. }
        )
    });
    serve(
        &server,
        "POST",
        "/audioscrobbler/",
        json!({ "session": { "name": "listener", "key": "session-key" } }),
    );
    let held_reply = server.hold_next("POST", "/audioscrobbler/");
    fixture.settings.update(cx, |settings, cx| {
        settings.finish_scrobbler_connection(Scrobbler::Lastfm, cx);
        settings.disconnect_scrobbler(Scrobbler::Lastfm, cx);
    });
    wait_until(cx, |_| {
        server.requests_to("POST", "/audioscrobbler/").len() == 1
            && sink
                .labels
                .borrow()
                .contains(&"remove scrobbler lastfm".to_string())
    });
    held_reply.release();
    serve(
        &server,
        "GET",
        "/audioscrobbler/",
        json!({ "token": "next-token" }),
    );
    fixture.settings.update(cx, |settings, cx| {
        settings.start_scrobbler_connection(Scrobbler::Lastfm, cx)
    });
    wait_until(cx, |cx| {
        matches!(
            read_connection(&fixture, Scrobbler::Lastfm, cx).step,
            ConnectionStep::Authorized { .. }
        )
    });

    let pending_save = fixture
        .settings
        .read_with(cx, |settings, _| settings.save(|_| {}));
    let is_saved = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = is_saved.clone();
    cx.update(|_, cx| {
        cx.spawn(async move |_| {
            let _ = pending_save.await;
            flag.set(true);
        })
        .detach()
    });
    wait_until(cx, |_| is_saved.get());
    cx.run_until_parked();
    assert_eq!(
        read_connection(&fixture, Scrobbler::Lastfm, cx).step,
        ConnectionStep::Authorized {
            token: "next-token".into()
        }
    );
    assert!(read_stored(cx).scrobble.lastfm.is_none());
    assert!(!sink
        .labels
        .borrow()
        .contains(&"add scrobbler lastfm".to_string()));
}
