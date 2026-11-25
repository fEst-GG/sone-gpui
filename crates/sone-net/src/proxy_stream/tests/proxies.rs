use super::*;

#[tokio::test]
async fn a_direct_route_dials_the_host() {
    let (listener, port) = listen().await;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        echo_once(&mut stream).await;
    });
    let http = ProxiedHttp::from_plan(
        &crate::proxy::ProxyPlan::Direct,
        &HostCaps::assume_all_present(),
    );
    ping(
        http.connect_stream(&format!("ws://127.0.0.1:{port}/socket"))
            .await
            .unwrap(),
    )
    .await;
    server.await.unwrap();
}

#[tokio::test]
async fn an_http_proxy_gets_a_connect_request_with_its_login() {
    let (listener, proxy_port) = listen().await;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let head = read_head(&mut stream).await;
        stream
            .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
            .await
            .unwrap();
        echo_once(&mut stream).await;
        head
    });
    let http = make_proxied_http(&make_proxy_settings(ProxyType::Http, proxy_port, true));
    ping(
        http.connect_stream("ws://localhost:9/socket")
            .await
            .unwrap(),
    )
    .await;
    let head = server.await.unwrap();
    assert!(
        head.starts_with("CONNECT localhost:9 HTTP/1.1\r\n"),
        "{head}"
    );
    assert!(
        head.contains("Proxy-Authorization: Basic dXNlcjpzZWNyZXQ=\r\n"),
        "{head}"
    );
}

#[tokio::test]
async fn an_http_proxy_that_refuses_the_tunnel_is_an_error() {
    let (listener, proxy_port) = listen().await;
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        read_head(&mut stream).await;
        stream
            .write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\n\r\n")
            .await
            .unwrap();
    });
    let http = make_proxied_http(&make_proxy_settings(ProxyType::Http, proxy_port, false));
    let error = http
        .connect_stream("ws://localhost:9/")
        .await
        .err()
        .unwrap();
    assert!(error.to_string().contains("407"), "{error}");
}

#[tokio::test]
async fn a_socks5_proxy_gets_the_host_name_and_the_login() {
    let (listener, proxy_port) = listen().await;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut greeting = [0u8; 4];
        stream.read_exact(&mut greeting).await.unwrap();
        stream.write_all(&[0x05, 0x02]).await.unwrap();
        let mut login = [0u8; 3 + 4 + 6];
        stream.read_exact(&mut login).await.unwrap();
        stream.write_all(&[0x01, 0x00]).await.unwrap();
        let mut request = [0u8; 5 + 9 + 2];
        stream.read_exact(&mut request).await.unwrap();
        stream
            .write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
            .await
            .unwrap();
        echo_once(&mut stream).await;
        (greeting, login, request)
    });
    let http = make_proxied_http(&make_proxy_settings(ProxyType::Socks5, proxy_port, true));
    ping(http.connect_stream("ws://localhost:9/").await.unwrap()).await;
    let (greeting, login, request) = server.await.unwrap();
    assert_eq!(greeting, [0x05, 0x02, 0x00, 0x02]);
    assert_eq!(&login, b"\x01\x04user\x06secret");
    assert_eq!(&request[..5], &[0x05, 0x01, 0x00, 0x03, 9]);
    assert_eq!(&request[5..14], b"localhost");
    assert_eq!(&request[14..], &9u16.to_be_bytes());
}

#[tokio::test]
async fn a_socks5_proxy_gets_ip_literals_as_addresses() {
    let (listener, proxy_port) = listen().await;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut greeting = [0u8; 3];
        stream.read_exact(&mut greeting).await.unwrap();
        stream.write_all(&[0x05, 0x00]).await.unwrap();
        let mut request = [0u8; 4 + 4 + 2];
        stream.read_exact(&mut request).await.unwrap();
        stream
            .write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
            .await
            .unwrap();
        echo_once(&mut stream).await;
        request
    });
    let http = make_proxied_http(&make_proxy_settings(ProxyType::Socks5, proxy_port, false));
    ping(http.connect_stream("ws://127.0.0.1:9/").await.unwrap()).await;
    let request = server.await.unwrap();
    assert_eq!(&request[..8], &[0x05, 0x01, 0x00, 0x01, 127, 0, 0, 1]);
}
