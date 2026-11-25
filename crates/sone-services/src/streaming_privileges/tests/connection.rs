use super::*;

#[tokio::test]
async fn nothing_connects_until_signed_in() {
    let fixture = Fixture::start().await;
    fixture.privileges.set_online(true);
    fixture.privileges.notify_user_action();
    fixture.privileges.notify_tokens_refreshed();
    for _ in 0..5 {
        tokio::task::yield_now().await;
    }
    assert_eq!(*fixture.host.requests.borrow(), 0);

    fixture.privileges.connect();

    await_within(fixture.socket.wait_for_connections(1)).await;
}

#[tokio::test]
async fn signing_out_closes_the_socket_and_stays_closed() {
    let fixture = Fixture::start().await;
    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(1)).await;

    fixture.privileges.disconnect();
    await_within(fixture.socket.wait_for_closed(1)).await;
    fixture.privileges.set_online(false);
    fixture.privileges.set_online(true);
    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(2)).await;
    assert_eq!(*fixture.host.requests.borrow(), 2);
}

#[tokio::test]
async fn a_reconnect_message_fetches_a_new_address_and_connects_again() {
    let fixture = Fixture::start().await;
    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(1)).await;

    fixture.socket.send(r#"{"type":"RECONNECT"}"#);

    await_within(fixture.socket.wait_for_connections(2)).await;
    assert_eq!(*fixture.host.requests.borrow(), 2);
}

#[tokio::test]
async fn a_socket_closed_by_the_server_is_reopened() {
    let fixture = Fixture::start().await;
    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(1)).await;

    fixture.socket.close_connections();

    await_within(fixture.socket.wait_for_connections(2)).await;
}

#[tokio::test]
async fn a_rejected_session_is_not_retried() {
    let slow_backoff = Backoff {
        initial: Duration::from_secs(3600),
        max: Duration::from_secs(3600),
    };
    let fixture = Fixture::with_backoff(
        slow_backoff,
        |host| {
            host.replies
                .lock()
                .unwrap()
                .push_back(Err(UrlError::Rejected))
        },
        false,
        make_direct_http(),
    )
    .await;
    fixture.privileges.connect();
    fixture.wait_for_requests(1).await;

    fixture.privileges.connect();

    fixture.wait_for_requests(2).await;
    await_within(fixture.socket.wait_for_connections(1)).await;
}

#[tokio::test]
async fn going_offline_closes_the_socket_and_coming_back_reopens_it() {
    let fixture = Fixture::start().await;
    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(1)).await;

    fixture.privileges.set_online(false);
    await_within(fixture.socket.wait_for_closed(1)).await;
    fixture.privileges.set_online(true);

    await_within(fixture.socket.wait_for_connections(2)).await;
}

#[tokio::test]
async fn a_refreshed_token_replaces_an_open_socket_but_not_an_address_request() {
    let fixture = Fixture::with_backoff(Backoff::fast(), |_| {}, true, make_direct_http()).await;
    fixture.privileges.connect();
    fixture.wait_for_requests(1).await;

    fixture.privileges.notify_tokens_refreshed();
    for _ in 0..5 {
        tokio::task::yield_now().await;
    }
    fixture.host.gate.as_ref().unwrap().notify_one();
    await_within(fixture.socket.wait_for_connections(1)).await;
    assert_eq!(*fixture.host.requests.borrow(), 1);

    fixture.privileges.notify_tokens_refreshed();
    fixture.wait_for_requests(2).await;
    fixture.host.gate.as_ref().unwrap().notify_one();
    await_within(fixture.socket.wait_for_connections(2)).await;
}

#[tokio::test]
async fn a_changed_proxy_plan_closes_the_socket_that_used_the_old_route() {
    let http = make_direct_http();
    let fixture = Fixture::with_backoff(Backoff::fast(), |_| {}, false, http.clone()).await;
    fixture.privileges.connect();
    fixture.privileges.notify_user_action();
    await_within(fixture.socket.wait_for_messages(1)).await;

    http.block("proxy unusable");

    await_within(fixture.socket.wait_for_closed(1)).await;
    fixture.wait_for_requests(2).await;
    assert_eq!(fixture.socket.connection_count(), 1);
}

#[tokio::test]
async fn re_applying_the_same_plan_keeps_the_socket() {
    let http = make_direct_http();
    let fixture = Fixture::with_backoff(Backoff::fast(), |_| {}, false, http.clone()).await;
    fixture.privileges.connect();
    fixture.privileges.notify_user_action();
    await_within(fixture.socket.wait_for_messages(1)).await;

    http.replace(&ProxyPlan::Direct, &make_caps()).unwrap();
    for _ in 0..5 {
        tokio::task::yield_now().await;
    }
    fixture.privileges.notify_user_action();

    await_within(fixture.socket.wait_for_messages(2)).await;
    assert_eq!(fixture.socket.connection_count(), 1);
    assert_eq!(fixture.socket.closed_count(), 0);
}

#[tokio::test]
async fn a_refused_handshake_reports_nothing_of_the_address() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(stream.read_u8().await.unwrap());
        }
        stream
            .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
            .await
            .unwrap();
    });
    let http = ProxiedHttp::from_plan(&ProxyPlan::Direct, &make_caps());
    let url = format!("ws://127.0.0.1:{port}/socket/PATHPART?token=SECRET");

    let error = actor::open(http, url, Duration::from_secs(5))
        .await
        .err()
        .unwrap();

    assert!(error.contains("403"), "{error}");
    assert!(
        !error.contains("SECRET") && !error.contains("PATHPART"),
        "{error}"
    );
}
