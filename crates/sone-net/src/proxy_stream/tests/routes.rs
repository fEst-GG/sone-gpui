use super::*;

#[tokio::test]
async fn a_blocked_plan_dials_nothing() {
    let (listener, port) = listen().await;
    let http = ProxiedHttp::blocked("proxy unusable");
    let error = http
        .connect_stream(&format!("ws://127.0.0.1:{port}/"))
        .await
        .err()
        .unwrap();
    assert!(matches!(error, ConnectError::Blocked(_)), "{error}");
    let accepted = tokio::time::timeout(std::time::Duration::ZERO, listener.accept()).await;
    assert!(accepted.is_err(), "a connection reached the listener");
}

#[test]
fn addresses_are_parsed_or_refused() {
    let parsed = |url: &str| Target::parse(url).map(|t| (t.is_tls, t.host, t.port)).ok();
    assert_eq!(
        parsed("wss://rt.example.com/x?y#z"),
        Some((true, "rt.example.com".into(), 443))
    );
    assert_eq!(
        parsed("wss://rt.example.com:8443"),
        Some((true, "rt.example.com".into(), 8443))
    );
    assert_eq!(parsed("ws://[::1]:7/"), Some((false, "::1".into(), 7)));
    assert_eq!(
        parsed("ws://localhost/"),
        Some((false, "localhost".into(), 80))
    );
    assert_eq!(parsed("ws://rt.example.com/"), None);
    assert_eq!(parsed("ws://127.evil.example/"), None);
    assert_eq!(parsed("ws://127.0.0.1.evil.example/"), None);
    assert_eq!(
        parsed("ws://127.0.0.2:9/"),
        Some((false, "127.0.0.2".into(), 9))
    );
    assert_eq!(parsed("https://rt.example.com/"), None);
    assert_eq!(parsed("wss://user@rt.example.com/"), None);
    assert_eq!(parsed("wss://rt.example.com:0/"), None);
    assert_eq!(parsed("wss:///x"), None);
}

#[tokio::test]
async fn applying_new_proxy_settings_redirects_the_next_connection() {
    let (listener, proxy_port) = listen().await;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let head = read_head(&mut stream).await;
        stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
        echo_once(&mut stream).await;
        head
    });
    let caps = HostCaps::assume_all_present();
    let http = ProxiedHttp::from_plan(&crate::proxy::ProxyPlan::Direct, &caps);
    http.apply(
        &make_proxy_settings(ProxyType::Http, proxy_port, false),
        &caps,
    )
    .unwrap();
    ping(http.connect_stream("ws://localhost:9/").await.unwrap()).await;
    assert!(server.await.unwrap().starts_with("CONNECT localhost:9 "));
}

#[tokio::test]
async fn a_direct_route_follows_the_system_proxy_the_environment_named() {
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
    let proxy = format!("http://env:pw@127.0.0.1:{proxy_port}/");
    let env = make_system_env(Some(&proxy), None, None);

    let stream = http
        .connect_stream_with("ws://localhost:9/", &env)
        .await
        .unwrap();

    ping(stream).await;
    let head = server.await.unwrap();
    assert!(head.starts_with("CONNECT localhost:9 "), "{head}");
    assert!(
        head.contains("Proxy-Authorization: Basic ZW52OnB3\r\n"),
        "{head}"
    );
}

#[test]
fn the_system_proxy_is_picked_by_scheme_and_skipped_for_bypassed_hosts() {
    let target = |url: &str| Target::parse(url).unwrap();
    let env = make_system_env(
        Some("http://plain:1"),
        Some("socks5h://secure:2"),
        Some("corp.example, .lan"),
    );
    let uri = |route: Option<Route>| match route {
        Some(Route::Via { uri, .. }) => Some(uri),
        _ => None,
    };

    assert_eq!(
        uri(find_system_route(&env, &target("wss://rt.example.com/"))),
        Some("socks5h://secure:2".into())
    );
    assert_eq!(
        uri(find_system_route(&env, &target("ws://localhost/"))),
        Some("http://plain:1".into())
    );
    assert_eq!(
        uri(find_system_route(&env, &target("wss://corp.example/"))),
        None
    );
    assert_eq!(
        uri(find_system_route(&env, &target("wss://nas.lan/"))),
        None
    );
    assert_eq!(
        uri(find_system_route(&env, &target("wss://notcorp.example/"))),
        Some("socks5h://secure:2".into())
    );
    assert_eq!(
        uri(find_system_route(
            &make_system_env(None, None, None),
            &target("wss://rt.example.com/")
        )),
        None
    );
}

#[tokio::test]
async fn a_proxy_whose_client_cannot_be_built_blocks_the_socket_too() {
    let mut settings = make_proxy_settings(ProxyType::Socks5, 1080, false);
    settings.host = "no-such-host.invalid".into();
    let http = make_proxied_http(&settings);
    assert!(http.client().is_err());

    let error = http
        .connect_stream("ws://localhost:9/")
        .await
        .err()
        .unwrap();

    assert!(matches!(error, ConnectError::Blocked(_)), "{error}");
}

#[tokio::test]
async fn an_unusable_address_error_carries_no_part_of_the_address() {
    let http = ProxiedHttp::from_plan(
        &crate::proxy::ProxyPlan::Direct,
        &HostCaps::assume_all_present(),
    );
    let urls = [
        "https://rt.example.com/socket/TOKEN?token=SECRET",
        "ws://rt.example.com/socket/TOKEN?token=SECRET",
        "wss://user:SECRET@rt.example.com/TOKEN",
    ];
    for url in urls {
        let error = http.connect_stream(url).await.err().unwrap().to_string();
        assert!(
            !error.contains("SECRET") && !error.contains("TOKEN"),
            "{error}"
        );
    }
}
