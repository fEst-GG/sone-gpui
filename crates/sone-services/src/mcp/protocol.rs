use serde_json::{json, Map, Value};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::call::{ToolCall, ToolError};
use super::catalog::{find_tool, list_tools};

pub(super) const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;

const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const INSTRUCTIONS: &str = "SONE: TIDAL music player. Tools cover catalog search, favorites, \
    playlists, playback, and queue control.";

struct RpcError {
    code: i64,
    message: String,
}

impl RpcError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

pub(super) fn format_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
}

pub(super) async fn answer(message: Value, calls: &UnboundedSender<ToolCall>) -> Option<Value> {
    let Value::Object(fields) = message else {
        let reason = match message.is_array() {
            true => "Batch requests are not supported",
            false => "A request must be a JSON object",
        };
        return Some(format_error(Value::Null, INVALID_REQUEST, reason));
    };
    let method = fields.get("method").and_then(Value::as_str);
    let is_response = fields.contains_key("result") || fields.contains_key("error");
    match (method, fields.get("id")) {
        (Some(_), None) => None,
        (None, Some(_)) if is_response => None,
        (None, id) => Some(format_error(
            id.cloned().unwrap_or_default(),
            INVALID_REQUEST,
            "Missing method",
        )),
        (Some(method), Some(id)) => {
            let result = run_method(method, fields.get("params"), calls).await;
            Some(match result {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err(error) => format_error(id.clone(), error.code, &error.message),
            })
        }
    }
}

async fn run_method(
    method: &str,
    params: Option<&Value>,
    calls: &UnboundedSender<ToolCall>,
) -> Result<Value, RpcError> {
    match method {
        "initialize" => Ok(describe_server(params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": list_tools() })),
        "tools/call" => call_tool(params, calls).await,
        _ => Err(RpcError::new(
            METHOD_NOT_FOUND,
            format!("Method not found: {method}"),
        )),
    }
}

fn describe_server(params: Option<&Value>) -> Value {
    let requested_version = params
        .and_then(|params| params.get("protocolVersion"))
        .and_then(Value::as_str);
    let version = PROTOCOL_VERSIONS
        .into_iter()
        .find(|version| Some(*version) == requested_version)
        .unwrap_or(PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "sone", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

async fn call_tool(
    params: Option<&Value>,
    calls: &UnboundedSender<ToolCall>,
) -> Result<Value, RpcError> {
    let params = params
        .and_then(Value::as_object)
        .ok_or_else(|| RpcError::new(INVALID_PARAMS, "tools/call needs params"))?;
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::new(INVALID_PARAMS, "tools/call needs a tool name"))?;
    let tool = find_tool(name)
        .ok_or_else(|| RpcError::new(INVALID_PARAMS, format!("Unknown tool: {name}")))?;
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => Value::Object(Map::new()),
        Some(arguments @ Value::Object(_)) => arguments.clone(),
        Some(_) => return Err(RpcError::new(INVALID_PARAMS, "arguments must be an object")),
    };
    let (reply, reply_receiver) = oneshot::channel();
    let call = ToolCall {
        name: tool.name,
        arguments,
        reply,
    };
    let make_unavailable_error = || RpcError::new(INTERNAL_ERROR, "SONE could not run the tool");
    calls.send(call).map_err(|_| make_unavailable_error())?;
    match reply_receiver.await.map_err(|_| make_unavailable_error())? {
        Ok(value) => Ok(format_content(value.to_string(), false)),
        Err(ToolError::InvalidArguments(message)) => Err(RpcError::new(INVALID_PARAMS, message)),
        Err(ToolError::Failure(message)) => Ok(format_content(message, true)),
    }
}

fn format_content(text: String, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error,
    })
}
