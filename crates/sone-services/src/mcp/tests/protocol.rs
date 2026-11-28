use std::collections::HashSet;

use serde_json::{json, Value};
use tokio::sync::mpsc::unbounded_channel;

use super::{make_call, make_config, make_request, start_answering, Exchange, TOKEN};
use crate::mcp::{McpServer, TOOLS};

async fn exchange(server: &McpServer, body: Value) -> Value {
    let reply = Exchange::post(server.port(), &body)
        .send(server.port())
        .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.json()
}

#[tokio::test]
async fn initialize_negotiates_the_protocol_version() {
    let server = start_answering().await;
    for (requested_version, answered_version) in [
        ("2025-03-26", "2025-03-26"),
        ("2024-11-05", "2024-11-05"),
        ("2099-01-01", "2025-06-18"),
    ] {
        let params = json!({
            "protocolVersion": requested_version,
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "1" },
        });
        let reply = exchange(&server, make_request(1, "initialize", params)).await;
        assert_eq!(reply["id"], 1);
        let result = &reply["result"];
        assert_eq!(result["protocolVersion"], answered_version);
        assert_eq!(result["serverInfo"]["name"], "sone");
        assert_eq!(
            result["capabilities"],
            json!({ "tools": { "listChanged": false } })
        );
    }
}

#[tokio::test]
async fn notifications_and_client_responses_are_accepted_without_a_body() {
    let server = start_answering().await;
    let port = server.port();
    let notification = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let response = json!({ "jsonrpc": "2.0", "id": 4, "result": {} });
    for body in [notification, response] {
        let reply = Exchange::post(port, &body).send(port).await;
        assert_eq!((reply.status, reply.body.as_str()), (202, ""));
    }
}

#[tokio::test]
async fn ping_answers_an_empty_result() {
    let server = start_answering().await;
    let reply = exchange(&server, make_request(3, "ping", Value::Null)).await;
    assert_eq!(reply, json!({ "jsonrpc": "2.0", "id": 3, "result": {} }));
}

#[tokio::test]
async fn tools_list_describes_every_tool_with_an_object_schema() {
    let server = start_answering().await;
    let reply = exchange(&server, make_request(2, "tools/list", json!({}))).await;
    let tools = reply["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 34);
    let names: HashSet<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), TOOLS.len());
    for tool in tools {
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object", "{tool}");
        assert!(!tool["description"].as_str().unwrap().is_empty());
        for required in schema["required"].as_array().unwrap() {
            assert!(schema["properties"][required.as_str().unwrap()].is_object());
        }
    }
    let play_tool = tools
        .iter()
        .find(|tool| tool["name"] == "play_tracks")
        .unwrap();
    assert_eq!(
        play_tool["inputSchema"]["required"],
        json!(["track_ids", "action"])
    );
}

#[tokio::test]
async fn a_tool_call_reaches_the_app_and_returns_its_json_as_text() {
    let server = start_answering().await;
    let reply = exchange(
        &server,
        make_call("search_tracks", json!({ "query": "air" })),
    )
    .await;
    let result = &reply["result"];
    assert_eq!(result["isError"], false);
    let text = result["content"][0]["text"].as_str().unwrap();
    let echo: Value = serde_json::from_str(text).unwrap();
    assert_eq!(
        echo,
        json!({ "tool": "search_tracks", "arguments": { "query": "air" } })
    );
}

#[tokio::test]
async fn a_call_without_arguments_passes_an_empty_object() {
    let server = start_answering().await;
    let body = make_request(7, "tools/call", json!({ "name": "pause" }));
    let reply = exchange(&server, body).await;
    let text = reply["result"]["content"][0]["text"].as_str().unwrap();
    let echo: Value = serde_json::from_str(text).unwrap();
    assert_eq!(echo, json!({ "tool": "pause", "arguments": {} }));
}

#[tokio::test]
async fn tool_failures_are_results_and_bad_arguments_are_errors() {
    let server = start_answering().await;
    let failure_reply = exchange(
        &server,
        make_call("search_tracks", json!({ "query": "broken" })),
    )
    .await;
    assert_eq!(failure_reply["result"]["isError"], true);
    assert_eq!(
        failure_reply["result"]["content"][0]["text"],
        "TIDAL is unreachable"
    );
    let invalid_reply = exchange(
        &server,
        make_call("search_tracks", json!({ "query": "invalid" })),
    )
    .await;
    assert_eq!(invalid_reply["error"]["code"], -32602);
    assert_eq!(invalid_reply["error"]["message"], "query is invalid");
}

#[tokio::test]
async fn malformed_calls_are_rejected_before_reaching_the_app() {
    let (calls, mut call_receiver) = unbounded_channel();
    let server = McpServer::start(&make_config(0, TOKEN), calls)
        .await
        .unwrap();
    let cases = [
        (make_call("read_session_file", json!({})), -32602),
        (
            make_request(
                7,
                "tools/call",
                json!({ "name": "pause", "arguments": [1] }),
            ),
            -32602,
        ),
        (make_request(7, "tools/call", json!({})), -32602),
        (make_request(7, "resources/list", json!({})), -32601),
        (json!({ "jsonrpc": "2.0", "id": 9 }), -32600),
        (json!([make_request(1, "ping", Value::Null)]), -32600),
        (json!("ping"), -32600),
    ];
    for (body, code) in cases {
        let reply = exchange(&server, body.clone()).await;
        assert_eq!(reply["error"]["code"], code, "{body}");
    }
    assert!(call_receiver.try_recv().is_err());
}

#[tokio::test]
async fn invalid_json_is_a_parse_error() {
    let server = start_answering().await;
    let port = server.port();
    let reply = Exchange::post(port, &Value::Null)
        .with_body("{\"jsonrpc\": ")
        .send(port)
        .await;
    assert_eq!(reply.status, 400);
    assert_eq!(reply.json()["error"]["code"], -32700);
}

#[tokio::test]
async fn a_call_the_app_cannot_take_is_an_internal_error() {
    let (calls, call_receiver) = unbounded_channel();
    drop(call_receiver);
    let server = McpServer::start(&make_config(0, TOKEN), calls)
        .await
        .unwrap();
    let reply = exchange(&server, make_call("pause", json!({}))).await;
    assert_eq!(reply["error"]["code"], -32603);
}
