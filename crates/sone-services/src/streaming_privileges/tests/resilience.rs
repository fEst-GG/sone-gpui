use super::*;

#[tokio::test]
async fn failed_address_requests_are_retried_until_one_works() {
    let fixture = Fixture::with_backoff(
        Backoff::fast(),
        |host| {
            let mut replies = host.replies.lock().unwrap();
            replies.push_back(Err(UrlError::Failed("offline".into())));
            replies.push_back(Err(UrlError::Failed("offline".into())));
        },
        false,
        make_direct_http(),
    )
    .await;

    fixture.privileges.connect();

    await_within(fixture.socket.wait_for_connections(1)).await;
    assert_eq!(*fixture.host.requests.borrow(), 3);
}

#[tokio::test]
async fn the_socket_is_dialed_through_the_proxy() {
    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let settings = ProxySettings {
        enabled: true,
        proxy_type: ProxyType::Http,
        host: "127.0.0.1".into(),
        port: proxy.local_addr().unwrap().port(),
        username: None,
        password: None,
    };
    let http = ProxiedHttp::from_plan(&plan(&settings, &make_caps()).unwrap(), &make_caps());
    let fixture = Fixture::with_backoff(Backoff::fast(), |_| {}, false, http).await;
    let upstream = fixture.socket.url();
    let relay = tokio::spawn(async move {
        let (mut client, _) = proxy.accept().await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(client.read_u8().await.unwrap());
        }
        let address = upstream.trim_start_matches("ws://").trim_end_matches('/');
        let mut server = TcpStream::connect(address).await.unwrap();
        client
            .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
            .await
            .unwrap();
        let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
        String::from_utf8(head).unwrap()
    });

    fixture.privileges.connect();

    await_within(fixture.socket.wait_for_connections(1)).await;
    fixture.privileges.disconnect();
    let head = await_within(relay).await.unwrap();
    assert!(head.starts_with("CONNECT 127.0.0.1:"), "{head}");
}

#[tokio::test]
async fn a_blocked_proxy_keeps_the_socket_closed_and_retrying() {
    let fixture = Fixture::with_backoff(
        Backoff::fast(),
        |_| {},
        false,
        ProxiedHttp::blocked("proxy unusable"),
    )
    .await;

    fixture.privileges.connect();

    fixture.wait_for_requests(3).await;
    assert!(fixture.socket.messages().is_empty());
    fixture.privileges.disconnect();
}

#[test]
fn the_backoff_doubles_to_its_cap_and_jitters_between_half_and_whole() {
    let backoff = Backoff {
        initial: Duration::from_secs(1),
        max: Duration::from_secs(60),
    };
    let delays: Vec<_> = (0..8).map(|attempt| backoff.delay(attempt, 1.)).collect();
    let seconds: Vec<_> = delays.iter().map(Duration::as_secs).collect();
    assert_eq!(seconds, [1, 2, 4, 8, 16, 32, 60, 60]);
    assert_eq!(backoff.delay(3, 0.), Duration::from_secs(4));
    assert_eq!(backoff.delay(3, 0.5), Duration::from_secs(6));
    assert_eq!(backoff.delay(500, 1.), Duration::from_secs(60));
}

#[tokio::test]
async fn a_socket_that_stops_answering_is_replaced() {
    let fixture = Fixture::build(make_quick_options(), |_| {}, false, make_direct_http()).await;
    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(1)).await;

    fixture.socket.stall_connections();

    await_within(fixture.socket.wait_for_connections(2)).await;
}

#[tokio::test]
async fn a_handshake_that_never_answers_is_abandoned_and_retried() {
    let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let silent_url = format!("ws://127.0.0.1:{}/", silent.local_addr().unwrap().port());
    let fixture = Fixture::build(
        make_quick_options(),
        |host| host.replies.lock().unwrap().push_back(Ok(silent_url)),
        false,
        make_direct_http(),
    )
    .await;
    let silent_connection = tokio::spawn(async move { silent.accept().await });

    fixture.privileges.connect();

    await_within(fixture.socket.wait_for_connections(1)).await;
    assert_eq!(*fixture.host.requests.borrow(), 2);
    silent_connection.abort();
}

#[tokio::test]
async fn a_server_that_closes_at_once_is_retried_ever_more_slowly() {
    let backoff = Backoff {
        initial: Duration::from_millis(10),
        max: Duration::from_secs(10),
    };
    let fixture = Fixture::with_backoff(backoff, |_| {}, false, make_direct_http()).await;
    fixture.socket.close_new_connections(true);
    let started_at = std::time::Instant::now();

    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(6)).await;

    assert!(started_at.elapsed() >= Duration::from_millis(120));
}
