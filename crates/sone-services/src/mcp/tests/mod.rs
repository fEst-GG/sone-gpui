mod limits;
mod protocol;
mod rejection;
mod service;

use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
use tokio::time::timeout;

use super::{McpConfig, McpServer, ToolCall, ToolError};

const DEADLINE: Duration = Duration::from_secs(5);
const TOKEN: &str = "0123456789abcdef0123456789abcdef";

struct Reply {
    status: u16,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", self.body))
    }
}

struct Exchange<'a> {
    method: &'a str,
    path: String,
    headers: Vec<String>,
    body: String,
}

impl<'a> Exchange<'a> {
    fn post(port: u16, body: &Value) -> Self {
        Self {
            method: "POST",
            path: format!("/{TOKEN}/mcp"),
            headers: vec![
                format!("Host: 127.0.0.1:{port}"),
                "Content-Type: application/json".into(),
                "Accept: application/json, text/event-stream".into(),
            ],
            body: body.to_string(),
        }
    }

    fn with_method(mut self, method: &'a str) -> Self {
        self.method = method;
        self
    }

    fn with_path(mut self, path: &str) -> Self {
        self.path = path.into();
        self
    }

    fn with_header(mut self, name: &str, value: &str) -> Self {
        let prefix = format!("{name}:");
        self.headers.retain(|header| {
            !header
                .to_ascii_lowercase()
                .starts_with(&prefix.to_ascii_lowercase())
        });
        self.headers.push(format!("{name}: {value}"));
        self
    }

    fn with_body(mut self, body: &str) -> Self {
        self.body = body.into();
        self
    }

    async fn send(self, port: u16) -> Reply {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut request = format!("{} {} HTTP/1.1\r\n", self.method, self.path);
        for header in &self.headers {
            request.push_str(&format!("{header}\r\n"));
        }
        request.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            self.body.len(),
            self.body
        ));
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        timeout(DEADLINE, stream.read_to_string(&mut response))
            .await
            .unwrap()
            .unwrap();
        let (head, body) = response.split_once("\r\n\r\n").unwrap_or((&response, ""));
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        Reply {
            status,
            body: body.to_string(),
        }
    }
}

fn make_request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn make_call(name: &str, arguments: Value) -> Value {
    make_request(
        7,
        "tools/call",
        json!({ "name": name, "arguments": arguments }),
    )
}

fn make_config(port: u16, token: &str) -> McpConfig {
    McpConfig {
        port,
        token: token.into(),
    }
}

fn answer_calls(mut calls: UnboundedReceiver<ToolCall>) {
    tokio::spawn(async move {
        while let Some(call) = calls.recv().await {
            let result = match call.arguments["query"].as_str() {
                Some("invalid") => Err(ToolError::InvalidArguments("query is invalid".into())),
                Some("broken") => Err(ToolError::Failure("TIDAL is unreachable".into())),
                _ => Ok(json!({ "tool": call.name, "arguments": call.arguments })),
            };
            call.reply.send(result);
        }
    });
}

async fn start_answering() -> McpServer {
    let (calls, call_receiver) = unbounded_channel();
    answer_calls(call_receiver);
    McpServer::start(&make_config(0, TOKEN), calls)
        .await
        .unwrap()
}
