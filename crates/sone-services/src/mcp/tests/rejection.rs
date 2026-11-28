use serde_json::Value;

use super::{make_request, start_answering, Exchange};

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
