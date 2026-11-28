use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use futures_util::stream::{self, Stream, StreamExt};
use tokio::sync::{broadcast, watch, OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinHandle;

use super::hub::{OverlayHub, Update};

const PAGE: &str = include_str!("page.html");
const DEFAULT_THEME_CSS: &str = include_str!("default_theme.css");
const MAX_EVENT_STREAMS: usize = 16;
const DRAIN_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone)]
struct Context {
    hub: Arc<OverlayHub>,
    shutdown_signal: watch::Receiver<bool>,
    permits: Arc<Semaphore>,
}

pub struct OverlayServer {
    address: SocketAddr,
    shutdown_sender: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl OverlayServer {
    pub async fn start(hub: Arc<OverlayHub>, host: &str, port: u16) -> Result<Self, String> {
        let ip = parse_host(host).ok_or_else(|| format!("Invalid host address: {host}"))?;
        let requested = SocketAddr::new(ip, port);
        let listener = tokio::net::TcpListener::bind(requested)
            .await
            .map_err(|e| describe_bind_error(&e, requested))?;
        let address = listener
            .local_addr()
            .map_err(|e| describe_bind_error(&e, requested))?;
        let (shutdown_sender, shutdown_receiver) = watch::channel(false);
        let context = Context {
            hub,
            shutdown_signal: shutdown_receiver.clone(),
            permits: Arc::new(Semaphore::new(MAX_EVENT_STREAMS)),
        };
        let router = Router::new()
            .route("/overlay", get(serve_page))
            .route("/overlay/state", get(serve_state))
            .route("/overlay/theme.css", get(serve_theme))
            .route("/overlay/events", get(serve_events))
            .with_state(context);
        let task = tokio::spawn(async move {
            let shutdown = wait_for_stop(shutdown_receiver);
            if let Err(e) = axum::serve(listener, router)
                .with_graceful_shutdown(shutdown)
                .await
            {
                log::error!("[overlay] server stopped: {e}");
            }
        });
        Ok(Self {
            address,
            shutdown_sender,
            task,
        })
    }

    pub fn url(&self) -> String {
        let ip = match self.address.ip() {
            ip if ip.is_unspecified() && ip.is_ipv6() => IpAddr::V6(Ipv6Addr::LOCALHOST),
            ip if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
            ip => ip,
        };
        format!(
            "http://{}/overlay",
            SocketAddr::new(ip, self.address.port())
        )
    }

    pub async fn shutdown(self) {
        let _ = self.shutdown_sender.send(true);
        let mut task = self.task;
        if tokio::time::timeout(DRAIN_TIMEOUT, &mut task)
            .await
            .is_err()
        {
            log::warn!("[overlay] connections did not drain; aborting");
            task.abort();
            let _ = task.await;
        }
    }
}

pub fn parse_host(host: &str) -> Option<IpAddr> {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.parse().ok()
}

fn describe_bind_error(error: &std::io::Error, address: SocketAddr) -> String {
    match error.kind() {
        ErrorKind::AddrInUse => format!("Port {} is already in use", address.port()),
        _ => format!("Could not listen on {address}: {error}"),
    }
}

async fn wait_for_stop(mut receiver: watch::Receiver<bool>) {
    let _ = receiver.wait_for(|is_stopped| *is_stopped).await;
}

async fn serve_page() -> Html<&'static str> {
    Html(PAGE)
}

async fn serve_state(State(context): State<Context>) -> Response {
    let headers = [(header::CONTENT_TYPE, "application/json")];
    (headers, context.hub.state_json()).into_response()
}

async fn serve_theme(State(context): State<Context>) -> Response {
    let css = Some(context.hub.theme_css())
        .filter(|css| !css.is_empty())
        .unwrap_or_else(|| DEFAULT_THEME_CSS.to_string());
    let headers = [
        (header::CONTENT_TYPE, "text/css; charset=utf-8"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (headers, css).into_response()
}

struct EventStream {
    updates: broadcast::Receiver<Update>,
    _permit: OwnedSemaphorePermit,
}

async fn serve_events(
    State(context): State<Context>,
) -> Result<Sse<impl Stream<Item = Result<Event, std::convert::Infallible>>>, StatusCode> {
    let permit = context
        .permits
        .clone()
        .try_acquire_owned()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let source = EventStream {
        updates: context.hub.subscribe(),
        _permit: permit,
    };
    let events = stream::unfold(source, |mut source| async move {
        loop {
            match source.updates.recv().await {
                Ok(Update::State(json)) => {
                    return Some((Ok(Event::default().event("state").data(json)), source));
                }
                Ok(Update::Theme) => {
                    return Some((Ok(Event::default().event("theme").data("reload")), source));
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });
    let events = events.take_until(wait_for_stop(context.shutdown_signal.clone()));
    Ok(Sse::new(events).keep_alive(KeepAlive::default()))
}
