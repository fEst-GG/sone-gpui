use fake_tidal::FakeTidal;
use gpui_kit::{TestAppContext, VisualTestContext};
use sone_net::proxy::{HostCaps, ProxyStatus};
use sone_net::{ProxySettings, ProxyType};

use super::setter_tests::{open, open_connected, read_stored, Fixture};
use super::{can_route_dash_audio, is_proxy_submittable};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::playback::AudioCall;
use crate::toast::Toaster;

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

fn open_proxied(cx: &mut TestAppContext) -> (Fixture, FakeTidal, &mut VisualTestContext) {
    let (fixture, server, cx) = open_connected(cx);
    fixture.settings.update(cx, |settings, _| {
        settings.use_test_proxy_probe("http://api.invalid/v1/ping")
    });
    (fixture, server, cx)
}

fn run_proxy_test(
    fixture: &Fixture,
    proxy: ProxySettings,
    cx: &mut VisualTestContext,
) -> Result<String, String> {
    let task = fixture
        .settings
        .read_with(cx, |settings, cx| settings.test_proxy(proxy, cx));
    let outcome = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = outcome.clone();
    cx.update(|_, cx| {
        cx.spawn(async move |_| *slot.borrow_mut() = Some(task.await))
            .detach()
    });
    wait_until(cx, |_| outcome.borrow().is_some());
    let result = outcome.borrow_mut().take().unwrap();
    result
}

fn proxy_calls(cx: &mut VisualTestContext) -> Vec<AudioCall> {
    let calls = cx.update(|_, cx| AppState::global(cx).audio_commands.calls());
    calls
        .into_iter()
        .filter(|call| matches!(call, AudioCall::SetProxy { .. }))
        .collect()
}

fn is_http_open(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| AppState::global(cx).http.client().is_ok())
}

#[test]
fn a_half_typed_proxy_is_withheld_but_turning_it_off_never_is() {
    let mut proxy = ProxySettings {
        enabled: true,
        host: "1".into(),
        port: 0,
        ..ProxySettings::default()
    };
    assert!(!is_proxy_submittable(&proxy));
    proxy.port = 8080;
    assert!(is_proxy_submittable(&proxy));
    proxy.host = "  ".into();
    assert!(!is_proxy_submittable(&proxy));
    proxy.enabled = false;
    proxy.port = 0;
    assert!(is_proxy_submittable(&proxy));
}

#[gpui_kit::test]
fn a_saved_proxy_reaches_the_stored_file_the_shared_client_and_the_audio_engine(
    cx: &mut TestAppContext,
) {
    let (fixture, server, cx) = open_proxied(cx);
    let consumer = cx.update(|_, cx| AppState::global(cx).http.clone());
    let changes = consumer.changes();
    let proxy = make_proxy(&server);

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_proxy(proxy.clone(), cx));
    wait_until(cx, |cx| proxy_calls(cx).len() == 1);

    let stored = read_stored(cx).proxy;
    assert_eq!(
        (stored.enabled, stored.host, stored.port),
        (true, proxy.host.clone(), proxy.port)
    );
    assert!(changes.has_changed().unwrap());
    assert!(consumer.client().is_ok());
    assert_eq!(
        proxy_calls(cx),
        [AudioCall::SetProxy {
            is_enabled: true,
            host: proxy.host,
            port: proxy.port
        }]
    );
    assert_eq!(
        fixture
            .settings
            .read_with(cx, |s, _| s.proxy_error().map(String::from)),
        None
    );
    let status = fixture.settings.read_with(cx, |s, cx| s.proxy_status(cx));
    assert!(matches!(status, ProxyStatus::Active { .. }));
}

#[gpui_kit::test]
fn an_unusable_proxy_is_saved_then_blocks_every_client_and_can_be_turned_off(
    cx: &mut TestAppContext,
) {
    let (fixture, _server, cx) = open_proxied(cx);
    let consumer = cx.update(|_, cx| AppState::global(cx).http.clone());
    let proxy = ProxySettings {
        enabled: true,
        host: "proxy.example".into(),
        port: 0,
        ..ProxySettings::default()
    };

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_proxy(proxy, cx));
    wait_until(cx, |cx| proxy_calls(cx).len() == 1);

    assert!(read_stored(cx).proxy.enabled);
    assert!(consumer.client().is_err());
    assert!(!is_http_open(cx));
    let error = fixture
        .settings
        .read_with(cx, |settings, _| settings.proxy_error().map(String::from))
        .unwrap();
    assert!(error.contains("port"), "{error}");
    let status = fixture.settings.read_with(cx, |s, cx| s.proxy_status(cx));
    assert!(matches!(status, ProxyStatus::Blocked { .. }));

    fixture
        .settings
        .update(cx, |settings, cx| settings.turn_off_proxy(cx).detach());
    wait_until(cx, |cx| proxy_calls(cx).len() == 2);

    let stored = read_stored(cx).proxy;
    assert_eq!(
        (stored.enabled, stored.host.as_str()),
        (false, "proxy.example")
    );
    assert!(consumer.client().is_ok());
    assert_eq!(
        fixture
            .settings
            .read_with(cx, |s, _| s.proxy_error().map(String::from)),
        None
    );
    let status = fixture.settings.read_with(cx, |s, cx| s.proxy_status(cx));
    assert_eq!(status, ProxyStatus::Off);
}

#[gpui_kit::test]
fn a_proxy_that_could_not_be_saved_changes_nothing(cx: &mut TestAppContext) {
    let (fixture, server, cx) = open_proxied(cx);
    let path = cx.update(|_, cx| AppState::global(cx).settings_file.path().to_path_buf());
    std::fs::write(&path, b"SONE\x01 foreign").unwrap();
    let proxy = make_proxy(&server);

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_proxy(proxy, cx));
    wait_until(cx, |cx| {
        cx.update(|_, cx| !Toaster::global(cx).read(cx).messages().is_empty())
    });
    cx.run_until_parked();

    assert!(proxy_calls(cx).is_empty());
    let status = fixture.settings.read_with(cx, |s, cx| s.proxy_status(cx));
    assert_eq!(status, ProxyStatus::Off);
}

#[gpui_kit::test]
fn testing_a_proxy_refuses_what_is_not_a_proxy(cx: &mut TestAppContext) {
    let (fixture, _server, cx) = open_proxied(cx);
    let direct = ProxySettings::default();
    let no_port = ProxySettings {
        enabled: true,
        host: "proxy.example".into(),
        port: 0,
        ..ProxySettings::default()
    };

    let direct_result = run_proxy_test(&fixture, direct, cx);
    let no_port_result = run_proxy_test(&fixture, no_port, cx);

    assert_eq!(
        direct_result,
        Err("No proxy configured — enable one before testing".to_string())
    );
    assert!(no_port_result.unwrap_err().contains("port"));
}

#[gpui_kit::test]
fn testing_a_proxy_sends_the_probe_through_it(cx: &mut TestAppContext) {
    let (fixture, server, cx) = open_proxied(cx);
    let proxy = make_proxy(&server);

    let result = run_proxy_test(&fixture, proxy, cx);

    assert_eq!(result, Ok("Connection successful".to_string()));
    assert_eq!(server.requests_to("GET", "/v1/ping").len(), 1);
}

#[gpui_kit::test]
fn a_blocked_client_cell_is_reported_as_blocked(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);

    let status = fixture.settings.read_with(cx, |s, cx| s.proxy_status(cx));

    assert!(matches!(status, ProxyStatus::Blocked { .. }));
}

#[gpui_kit::test]
fn the_last_of_two_quick_saves_decides_the_shared_client(cx: &mut TestAppContext) {
    let (fixture, server, cx) = open_proxied(cx);
    let blocked = ProxySettings {
        enabled: true,
        host: "proxy.example".into(),
        port: 0,
        ..ProxySettings::default()
    };

    fixture.settings.update(cx, |settings, cx| {
        settings.set_proxy(blocked, cx);
        settings.set_proxy(make_proxy(&server), cx);
    });
    wait_until(cx, |cx| {
        let last = proxy_calls(cx).pop();
        matches!(last, Some(AudioCall::SetProxy { is_enabled: true, port, .. }) if port != 0)
            && is_http_open(cx)
    });

    assert!(read_stored(cx).proxy.enabled);
    assert_eq!(
        fixture
            .settings
            .read_with(cx, |settings, _| settings.proxy_error().map(String::from)),
        None
    );
}

#[test]
fn dash_audio_is_routed_unless_a_proxy_lacks_the_legacy_demuxer() {
    let proxy = ProxySettings {
        enabled: true,
        proxy_type: ProxyType::Http,
        host: "127.0.0.1".into(),
        port: 8080,
        username: None,
        password: None,
    };
    let caps = HostCaps {
        has_dashdemux: true,
        has_curlhttpsrc: true,
        gst_version: (1, 26, 10),
    };
    let caps_without_dashdemux = HostCaps {
        has_dashdemux: false,
        ..caps
    };

    assert!(can_route_dash_audio(&proxy, &caps));
    assert!(!can_route_dash_audio(&proxy, &caps_without_dashdemux));
    let no_proxy = ProxySettings::default();
    assert!(can_route_dash_audio(&no_proxy, &caps_without_dashdemux));
}
