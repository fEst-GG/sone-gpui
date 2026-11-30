use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::call::ToolCall;
use super::dispatcher::Dispatcher;
use super::guard::{is_host_allowed, is_origin_allowed, is_token_match};
use super::listener::CappedListener;
use super::protocol::{answer, format_error, PARSE_ERROR};
use super::service::McpConfig;

const DRAIN_TIMEOUT: Duration = Duration::from_secs(3);
const BODY_TIMEOUT: Duration = match cfg!(test) {
    true => Duration::from_millis(300),
    false => Duration::from_secs(10),
};
const MAX_BODY_BYTES: usize = 1 << 20;

#[derive(Clone)]
struct Context {
    token_receiver: watch::Receiver<String>,
    port: u16,
    dispatcher: Arc<Dispatcher>,
}

pub struct McpServer {
    address: SocketAddr,
    token_sender: watch::Sender<String>,
    dispatcher: Arc<Dispatcher>,
    shutdown_sender: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl McpServer {
    pub async fn start(
        config: &McpConfig,
        calls: UnboundedSender<ToolCall>,
    ) -> Result<Self, String> {
        let bind_address = SocketAddr::from((Ipv4Addr::LOCALHOST, config.port));
        let listener = tokio::net::TcpListener::bind(bind_address)
            .await
            .map_err(|e| describe_bind_error(&e, bind_address))?;
        let address = listener
            .local_addr()
            .map_err(|e| describe_bind_error(&e, bind_address))?;
        let dispatcher = Arc::new(Dispatcher::new(calls));
        let (token_sender, token_receiver) = watch::channel(config.token.clone());
        let context = Context {
            token_receiver,
            port: address.port(),
            dispatcher: dispatcher.clone(),
        };
        let router = Router::new()
            .route("/{token}/mcp", any(serve))
            .with_state(context);
        let (shutdown_sender, mut shutdown_receiver) = watch::channel(false);
        let task = tokio::spawn(async move {
            let shutdown = async move {
                let _ = shutdown_receiver.wait_for(|is_stopped| *is_stopped).await;
            };
            if let Err(e) = axum::serve(CappedListener::new(listener), router)
                .with_graceful_shutdown(shutdown)
                .await
            {
                log::error!("[mcp] server stopped: {e}");
            }
        });
        Ok(Self {
            address,
            token_sender,
            dispatcher,
            shutdown_sender,
            task,
        })
    }

    pub fn url(&self) -> String {
        format!(
            "http://{}/{}/mcp",
            self.address,
            *self.token_sender.borrow()
        )
    }

    pub fn set_token(&self, token: &str) {
        self.token_sender.send_replace(token.to_string());
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    pub fn refuse_calls(&self) {
        self.dispatcher.refuse_calls();
    }

    pub async fn shutdown(self) {
        self.refuse_calls();
        let _ = self.shutdown_sender.send(true);
        let mut task = self.task;
        if tokio::time::timeout(DRAIN_TIMEOUT, &mut task)
            .await
            .is_err()
        {
            log::warn!("[mcp] connections did not drain; aborting");
            task.abort();
            let _ = task.await;
        }
    }
}

fn describe_bind_error(error: &std::io::Error, address: SocketAddr) -> String {
    match error.kind() {
        ErrorKind::AddrInUse => format!("Port {} is already in use", address.port()),
        _ => format!("Could not listen on {address}: {error}"),
    }
}

fn read_header(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers
        .get(name)
        .map(|value| value.to_str().unwrap_or_default())
}

async fn serve(
    State(context): State<Context>,
    Path(token): Path<String>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let host = read_header(&headers, header::HOST).or(uri.authority().map(|a| a.as_str()));
    if !is_host_allowed(host, context.port) {
        return (StatusCode::FORBIDDEN, "Host not allowed").into_response();
    }
    if !is_origin_allowed(read_header(&headers, header::ORIGIN)) {
        return (StatusCode::FORBIDDEN, "Origin not allowed").into_response();
    }
    if !is_token_match(&context.token_receiver.borrow(), &token) {
        return StatusCode::NOT_FOUND.into_response();
    }
    if method != Method::POST {
        let allow_header = [(header::ALLOW, "POST")];
        return (StatusCode::METHOD_NOT_ALLOWED, allow_header).into_response();
    }
    let content_type = read_header(&headers, header::CONTENT_TYPE).unwrap_or_default();
    let media_type = content_type.split(';').next().unwrap_or_default().trim();
    if !media_type.eq_ignore_ascii_case("application/json") {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    let declared_length = read_header(&headers, header::CONTENT_LENGTH)
        .and_then(|length| length.parse::<usize>().ok())
        .unwrap_or_default();
    if declared_length > MAX_BODY_BYTES {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let body = match tokio::time::timeout(BODY_TIMEOUT, to_bytes(body, MAX_BODY_BYTES)).await {
        Ok(Ok(body)) => body,
        Ok(Err(_)) => return StatusCode::BAD_REQUEST.into_response(),
        Err(_) => return StatusCode::REQUEST_TIMEOUT.into_response(),
    };
    // The token can be replaced while the body is still arriving.
    if !is_token_match(&context.token_receiver.borrow(), &token) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let reply = match serde_json::from_slice::<Value>(&body) {
        Ok(message) => answer(message, &context.dispatcher).await,
        Err(_) => {
            let error = format_error(Value::Null, PARSE_ERROR, "Parse error");
            return respond_json(StatusCode::BAD_REQUEST, error);
        }
    };
    match reply {
        Some(reply) => respond_json(StatusCode::OK, reply),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

fn respond_json(status: StatusCode, body: Value) -> Response {
    let headers = [(header::CONTENT_TYPE, "application/json")];
    (status, headers, body.to_string()).into_response()
}
