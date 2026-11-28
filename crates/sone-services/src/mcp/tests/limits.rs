use std::time::Instant;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::timeout;

use super::{
    make_call, make_config, make_request, start_answering, Exchange, Reply, DEADLINE, TOKEN,
};
use crate::mcp::{McpServer, ToolCall};

const MAX_CONNECTIONS: usize = 16;
const MAX_CALLS_IN_FLIGHT: usize = 4;

async fn read_to_end(stream: &mut TcpStream) -> String {
    let mut response = Vec::new();
    let _ = timeout(DEADLINE, stream.read_to_end(&mut response))
        .await
        .expect("the connection stayed open");
    String::from_utf8_lossy(&response).into_owned()
}

fn format_post(port: u16, headers: &str, body: &str) -> String {
    format!(
        "POST /{TOKEN}/mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         {headers}Connection: close\r\n\r\n{body}"
    )
}

async fn try_ping(port: u16) -> Option<u16> {
    let body = make_request(1, "ping", Value::Null).to_string();
    let request = format_post(port, &format!("Content-Length: {}\r\n", body.len()), &body);
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.ok()?;
    stream.write_all(request.as_bytes()).await.ok()?;
    let mut response = String::new();
    timeout(DEADLINE, stream.read_to_string(&mut response))
        .await
        .ok()?
        .ok()?;
    response.split(' ').nth(1)?.parse().ok()
}

#[tokio::test]
async fn a_body_that_arrives_too_slowly_times_out() {
    let server = start_answering().await;
    let port = server.port();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let head = format!(
        "POST /{TOKEN}/mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Content-Length: 100\r\nConnection: close\r\n\r\n{{\"jsonrpc\""
    );
    stream.write_all(head.as_bytes()).await.unwrap();

    let response = read_to_end(&mut stream).await;

    assert!(response.starts_with("HTTP/1.1 408"), "{response}");
}

#[tokio::test]
async fn a_call_after_dispatch_stops_is_refused() {
    let (calls, mut call_receiver) = unbounded_channel();
    let server = McpServer::start(&make_config(0, TOKEN), calls)
        .await
        .unwrap();
    let port = server.port();

    server.refuse_calls();
    let reply = Exchange::post(port, &make_call("pause", json!({})))
        .send(port)
        .await
        .json();

    assert_eq!(reply["result"]["isError"], true);
    assert_eq!(
        reply["result"]["content"][0]["text"],
        "The SONE MCP server is stopping"
    );
    assert!(call_receiver.try_recv().is_err());
}

#[tokio::test]
async fn idle_connections_are_capped_and_closed() {
    let server = start_answering().await;
    let port = server.port();
    let mut idle_streams = Vec::new();
    for _ in 0..MAX_CONNECTIONS {
        idle_streams.push(TcpStream::connect(("127.0.0.1", port)).await.unwrap());
    }

    let mut extra_stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let body = make_request(1, "ping", Value::Null).to_string();
    let request = format!(
        "POST /{TOKEN}/mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = extra_stream.write_all(request.as_bytes()).await;
    assert_eq!(read_to_end(&mut extra_stream).await, "");

    assert_eq!(read_to_end(&mut idle_streams[0]).await, "");
    let started_at = Instant::now();
    while try_ping(port).await != Some(200) {
        assert!(
            started_at.elapsed() < DEADLINE,
            "no connection slot came free"
        );
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn calls_beyond_the_limit_are_told_to_retry() {
    let (calls, mut call_receiver) = unbounded_channel::<ToolCall>();
    let server = McpServer::start(&make_config(0, TOKEN), calls)
        .await
        .unwrap();
    let port = server.port();
    let mut exchanges = Vec::new();
    for _ in 0..MAX_CALLS_IN_FLIGHT {
        let exchange = Exchange::post(port, &make_call("pause", json!({}))).send(port);
        exchanges.push(tokio::spawn(exchange));
    }
    let mut held_calls = Vec::new();
    for _ in 0..MAX_CALLS_IN_FLIGHT {
        held_calls.push(
            timeout(DEADLINE, call_receiver.recv())
                .await
                .unwrap()
                .unwrap(),
        );
    }

    let busy_reply = Exchange::post(port, &make_call("pause", json!({})))
        .send(port)
        .await
        .json();
    assert_eq!(busy_reply["result"]["isError"], true);
    let message = busy_reply["result"]["content"][0]["text"].as_str().unwrap();
    assert!(message.contains("retry"), "{message}");

    for call in held_calls {
        call.reply.send(Ok(json!({ "status": "ok" })));
    }
    for exchange in exchanges {
        let reply: Reply = timeout(DEADLINE, exchange).await.unwrap().unwrap();
        assert_eq!(reply.json()["result"]["isError"], false);
    }
}

#[tokio::test]
async fn a_call_whose_client_left_still_holds_its_slot() {
    let (calls, mut call_receiver) = unbounded_channel::<ToolCall>();
    let server = McpServer::start(&make_config(0, TOKEN), calls)
        .await
        .unwrap();
    let port = server.port();
    let body = make_call("pause", json!({})).to_string();
    let request = format_post(port, &format!("Content-Length: {}\r\n", body.len()), &body);
    let mut held_calls = Vec::new();
    for _ in 0..MAX_CALLS_IN_FLIGHT {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        held_calls.push(
            timeout(DEADLINE, call_receiver.recv())
                .await
                .unwrap()
                .unwrap(),
        );
        drop(stream);
    }

    let busy_reply = Exchange::post(port, &make_call("pause", json!({})))
        .send(port)
        .await
        .json();
    assert_eq!(busy_reply["result"]["isError"], true, "{busy_reply}");

    drop(held_calls);
    let exchange = tokio::spawn(Exchange::post(port, &make_call("pause", json!({}))).send(port));
    let call = timeout(DEADLINE, call_receiver.recv())
        .await
        .unwrap()
        .unwrap();
    call.reply.send(Ok(json!({ "status": "ok" })));
    let reply = timeout(DEADLINE, exchange).await.unwrap().unwrap();
    assert_eq!(reply.json()["result"]["isError"], false);
}

#[tokio::test]
async fn a_request_head_trickled_byte_by_byte_is_cut_off() {
    let server = start_answering().await;
    let port = server.port();
    let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let (mut reader, mut writer) = stream.into_split();
    let trickle = tokio::spawn(async move {
        let mut ticks = tokio::time::interval(std::time::Duration::from_millis(200));
        for byte in format_post(port, "", "").bytes().cycle() {
            ticks.tick().await;
            if writer.write_all(&[byte]).await.is_err() {
                return;
            }
        }
    });

    let mut response = Vec::new();
    let read_result = timeout(DEADLINE, reader.read_to_end(&mut response)).await;

    assert!(read_result.is_ok(), "the trickled connection stayed open");
    assert!(response.is_empty() || response.starts_with(b"HTTP/1.1 408"));
    trickle.abort();
}

#[tokio::test]
async fn an_oversized_or_broken_body_gets_the_matching_status() {
    let server = start_answering().await;
    let port = server.port();
    let cases = [
        ("Content-Length: 2097152\r\n", "{", "HTTP/1.1 413"),
        (
            "Transfer-Encoding: chunked\r\n",
            "zz\r\n{}\r\n0\r\n\r\n",
            "HTTP/1.1 400",
        ),
    ];
    for (headers, body, status) in cases {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream
            .write_all(format_post(port, headers, body).as_bytes())
            .await
            .unwrap();
        let response = read_to_end(&mut stream).await;
        assert!(response.starts_with(status), "{headers}: {response}");
    }
}
