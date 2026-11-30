use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use super::{make_request, start_answering, Exchange, DEADLINE, TOKEN};

fn ping() -> Value {
    make_request(1, "ping", Value::Null)
}

#[tokio::test]
async fn the_server_listens_on_loopback_only() {
    let server = start_answering().await;
    assert!(server.url().starts_with("http://127.0.0.1:"));
    assert!(server
        .url()
        .ends_with("/0123456789abcdef0123456789abcdef/mcp"));
}

#[tokio::test]
async fn a_wrong_or_missing_token_is_not_found() {
    let server = start_answering().await;
    let port = server.port();
    for path in [
        "/0123456789abcdef0123456789abcdee/mcp",
        "/0123456789abcdef/mcp",
        "/mcp",
        "/",
    ] {
        let reply = Exchange::post(port, &ping())
            .with_path(path)
            .send(port)
            .await;
        assert_eq!(reply.status, 404, "{path}");
    }
}

#[tokio::test]
async fn a_foreign_host_is_forbidden() {
    let server = start_answering().await;
    let port = server.port();
    for host in [
        "rebound.example".to_string(),
        format!("rebound.example:{port}"),
        "127.0.0.1:1".to_string(),
    ] {
        let reply = Exchange::post(port, &ping())
            .with_header("Host", &host)
            .send(port)
            .await;
        assert_eq!(reply.status, 403, "{host}");
    }
    let localhost = Exchange::post(port, &ping())
        .with_header("Host", &format!("localhost:{port}"))
        .send(port)
        .await;
    assert_eq!(localhost.status, 200);
}

#[tokio::test]
async fn a_browser_page_from_another_origin_is_forbidden() {
    let server = start_answering().await;
    let port = server.port();
    for origin in [
        "https://evil.example",
        "null",
        "http://localhost.evil.example",
    ] {
        let reply = Exchange::post(port, &ping())
            .with_header("Origin", origin)
            .send(port)
            .await;
        assert_eq!(reply.status, 403, "{origin}");
    }
    let local_reply = Exchange::post(port, &ping())
        .with_header("Origin", "http://localhost:6274")
        .send(port)
        .await;
    assert_eq!(local_reply.status, 200);
}

#[tokio::test]
async fn only_json_posts_are_served() {
    let server = start_answering().await;
    let port = server.port();
    for method in ["GET", "DELETE", "PUT"] {
        let reply = Exchange::post(port, &ping())
            .with_method(method)
            .send(port)
            .await;
        assert_eq!(reply.status, 405, "{method}");
    }
    for content_type in ["text/plain", "application/x-www-form-urlencoded"] {
        let reply = Exchange::post(port, &ping())
            .with_header("Content-Type", content_type)
            .send(port)
            .await;
        assert_eq!(reply.status, 415, "{content_type}");
    }
    let charset = Exchange::post(port, &ping())
        .with_header("Content-Type", "application/json; charset=utf-8")
        .send(port)
        .await;
    assert_eq!(charset.status, 200);
}

#[tokio::test]
async fn a_request_whose_token_is_replaced_mid_body_is_not_found() {
    let server = start_answering().await;
    let port = server.port();
    let body = ping().to_string();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let head = format!(
        "POST /{TOKEN}/mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nExpect: 100-continue\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    let mut interim_response = [0; 25];
    timeout(DEADLINE, stream.read_exact(&mut interim_response))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&interim_response, b"HTTP/1.1 100 Continue\r\n\r\n");

    server.set_token("fedcba9876543210fedcba9876543210");
    stream.write_all(body.as_bytes()).await.unwrap();
    let mut response = String::new();
    timeout(DEADLINE, stream.read_to_string(&mut response))
        .await
        .unwrap()
        .unwrap();

    assert!(response.starts_with("HTTP/1.1 404"), "{response}");
}
