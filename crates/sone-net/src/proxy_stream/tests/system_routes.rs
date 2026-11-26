use super::*;
use crate::proxy::Creds;

fn route_of(
    http: Option<&str>,
    https: Option<&str>,
    no_proxy: Option<&str>,
    url: &str,
) -> Option<(String, Option<(String, String)>)> {
    let env = make_system_env(http, https, no_proxy);
    match find_system_route(&env, &Target::parse(url).unwrap()) {
        Some(Route::Via { uri, creds }) => {
            Some((uri, creds.map(|Creds { user, pass }| (user, pass))))
        }
        _ => None,
    }
}

fn expected_via(uri: &str) -> Option<(String, Option<(String, String)>)> {
    Some((uri.to_string(), None))
}

#[test]
fn every_form_the_http_client_accepts_as_a_proxy_is_routed_through_it() {
    let cases = [
        ("proxy.local:8080", "http://proxy.local:8080", None),
        ("127.0.0.1:3128", "http://127.0.0.1:3128", None),
        ("proxy.local", "http://proxy.local:80", None),
        ("http://proxy.local", "http://proxy.local:80", None),
        ("http://proxy.local:80/", "http://proxy.local:80", None),
        ("HTTP://Proxy.Local:81", "http://Proxy.Local:81", None),
        ("https://proxy.local", "https://proxy.local:443", None),
        ("socks5://proxy.local", "socks5://proxy.local:80", None),
        ("socks5h://proxy.local:9", "socks5h://proxy.local:9", None),
        ("proxy.local:99999", "http://proxy.local:80", None),
        ("http://[::1]:3128", "http://[::1]:3128", None),
        ("http://[::1]", "http://[::1]:80", None),
        ("http://proxy.local:/x?y#z", "http://proxy.local:80", None),
        (
            "http://us%40er:p%3Aw%25@proxy.local:1",
            "http://proxy.local:1",
            Some(("us@er", "p:w%")),
        ),
        (
            "http://u:p%+5s%zz%4@proxy.local:1",
            "http://proxy.local:1",
            Some(("u", "p%+5s%zz%4")),
        ),
        (
            "user:secret@proxy.local:8080",
            "http://proxy.local:8080",
            Some(("user", "secret")),
        ),
        (
            "http://a@b:pw@proxy.local:1",
            "http://proxy.local:1",
            Some(("a", "")),
        ),
        (
            "http://:pw@proxy.local:1",
            "http://proxy.local:1",
            Some(("", "pw")),
        ),
        (
            "http://user@proxy.local:1",
            "http://proxy.local:1",
            Some(("user", "")),
        ),
        (
            "http://user:@proxy.local:1",
            "http://proxy.local:1",
            Some(("user", "")),
        ),
    ];
    for (value, uri, creds) in cases {
        let expected = Some((
            uri.to_string(),
            creds.map(|(user, pass)| (user.to_string(), pass.to_string())),
        ));
        let route = route_of(Some(value), None, None, "ws://localhost/");
        assert_eq!(route, expected, "{value}");
    }
}

#[test]
fn a_value_the_http_client_ignores_leaves_the_next_spelling_in_charge() {
    for value in [
        "",
        "   ",
        "  http://proxy.local:81  ",
        "ftp://proxy.local:21",
        "SOCKS5H://proxy.local:9",
        "http://pro%78y.local:1",
        "http://a:b:c",
        "pro_xy://h:1",
        "pro xy:80",
    ] {
        assert_eq!(parse_proxy(value), None, "{value:?}");
    }
}

#[test]
fn a_value_that_cannot_be_read_with_certainty_fails_closed() {
    let values = [
        "http://:8080",
        "socks4://proxy.local:1",
        "socks4a://proxy.local:1",
    ];
    for value in values {
        let route = route_of(Some(value), None, None, "ws://localhost/");
        assert_eq!(route, expected_via("unsupported://:0"), "{value}");
    }
}

#[test]
fn the_secure_slot_serves_secure_targets_only() {
    let route = |url| route_of(Some("http://plain:1"), Some("http://secure:2"), None, url);
    assert_eq!(
        route("wss://rt.example.com/"),
        expected_via("http://secure:2")
    );
    assert_eq!(route("ws://localhost/"), expected_via("http://plain:1"));
}

#[test]
fn no_proxy_bypasses_exactly_what_the_http_client_bypasses() {
    let cases = [
        ("example.com", "www.example.com", true),
        ("example.com", "example.com", true),
        ("example.com", "notexample.com", false),
        (".example.com", "example.com", true),
        (".example.com", "www.example.com", true),
        (".example.com", "notexample.com", false),
        ("*.example.com", "www.example.com", false),
        ("*", "anything.example", true),
        (" a.example , example.com ", "www.example.com", true),
        ("example.com:443", "example.com", false),
        ("example.com", "WWW.EXAMPLE.COM", true),
        ("10.0.0.0/8", "10.1.2.3", true),
        ("10.0.0.0/8", "11.1.2.3", false),
        ("10.1.2.3/8", "10.9.9.9", true),
        ("192.168.1.128/25", "192.168.1.200", true),
        ("192.168.1.128/25", "192.168.1.100", false),
        ("0.0.0.0/0", "8.8.8.8", true),
        ("10.0.0.1", "10.0.0.1", true),
        ("10.0.0.1", "10.0.0.2", false),
        ("10.0.0.0/33", "10.0.0.1", false),
        ("10.0.0.0/8", "[::1]", false),
        ("fd00::/8", "[fd12::1]", true),
        ("fd00::/8", "[fe80::1]", false),
        ("::1", "[::1]", true),
        ("1.2.3", "1.2.3.4", false),
        ("", "example.com", false),
        ("*", "10.1.2.3", false),
        ("example.com,", "example.com.", false),
        ("a,,b", "example.com.", false),
        ("Example.COM", "www.example.com", true),
    ];
    for (no_proxy, host, bypassed) in cases {
        let url = format!("wss://{host}/");
        let route = route_of(None, Some("http://secure:2"), Some(no_proxy), &url);
        let expected = if bypassed {
            None
        } else {
            expected_via("http://secure:2")
        };
        assert_eq!(route, expected, "no_proxy={no_proxy:?} host={host}");
    }
}

#[test]
fn the_environment_is_read_live_unless_startup_captured_it() {
    let read_variable = |name: &str| match name {
        "https_proxy" => Some("proxy.local:8080".to_string()),
        _ => None,
    };
    let captured = vec![("http_proxy".to_string(), "http://old:1".to_string())];

    let from_environment = crate::proxy_stream::system::resolve_system_env(&[], read_variable);
    let from_capture = crate::proxy_stream::system::resolve_system_env(&captured, read_variable);

    assert_eq!(
        from_environment.https,
        parse_proxy("http://proxy.local:8080")
    );
    assert_eq!(from_environment.http, None);
    assert_eq!(from_capture.http, parse_proxy("http://old:1"));
    assert_eq!(from_capture.https, None);
}

#[tokio::test]
async fn a_system_proxy_without_a_scheme_is_dialed_and_never_bypassed() {
    let (listener, proxy_port) = listen().await;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let head = read_head(&mut stream).await;
        stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
        echo_once(&mut stream).await;
        head
    });
    let http = ProxiedHttp::from_plan(
        &crate::proxy::ProxyPlan::Direct,
        &HostCaps::assume_all_present(),
    );
    let env = make_system_env(Some(&format!("127.0.0.1:{proxy_port}")), None, None);

    ping(
        http.connect_stream_with("ws://localhost:9/", &env)
            .await
            .unwrap(),
    )
    .await;

    assert!(server.await.unwrap().starts_with("CONNECT localhost:9 "));
}

#[tokio::test]
async fn a_system_proxy_that_cannot_be_used_stops_the_connection_instead_of_going_direct() {
    let (listener, port) = listen().await;
    let http = ProxiedHttp::from_plan(
        &crate::proxy::ProxyPlan::Direct,
        &HostCaps::assume_all_present(),
    );
    for value in [
        "https://127.0.0.1:1",
        "socks4://127.0.0.1:1",
        "http://:8080",
    ] {
        let env = make_system_env(Some(value), None, None);

        let error = http
            .connect_stream_with(&format!("ws://127.0.0.1:{port}/"), &env)
            .await
            .err()
            .unwrap();

        assert!(matches!(error, ConnectError::BadUrl), "{value}: {error}");
    }
    let accepted = tokio::time::timeout(std::time::Duration::ZERO, listener.accept()).await;
    assert!(accepted.is_err(), "a connection reached the listener");
}
