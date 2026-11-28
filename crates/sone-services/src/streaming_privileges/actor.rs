use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use sone_net::proxy_http::ProxiedHttp;
use sone_net::proxy_stream::BoxedStream;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::watch;
use tokio::time::{interval_at, Instant};
use tokio_tungstenite::tungstenite::{Bytes, Message};
use tokio_tungstenite::WebSocketStream;

use super::backoff::random_unit;
use super::message::{build_user_action, now_ms, parse, Incoming};
use super::state::{Interrupt, Stage, State};
use super::{Command, PrivilegesHost, PrivilegesOptions, TakeoverNotice, UrlError};

const MAX_ACTION_AGE_MS: u64 = 60_000;
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
const SEND_TIMEOUT: Duration = Duration::from_secs(5);

enum Outcome {
    Shutdown,
    Disconnect,
    Restart,
    Retry,
}

struct Context {
    host: Arc<dyn PrivilegesHost>,
    http: ProxiedHttp,
    options: PrivilegesOptions,
    commands: UnboundedReceiver<Command>,
    state: State,
    attempt: u32,
    plan_changes: watch::Receiver<u64>,
    epoch: Arc<AtomicU64>,
    session_epoch: u64,
}

pub(super) async fn run(
    host: Arc<dyn PrivilegesHost>,
    http: ProxiedHttp,
    options: PrivilegesOptions,
    commands: UnboundedReceiver<Command>,
    epoch: Arc<AtomicU64>,
) {
    let mut context = Context {
        host,
        plan_changes: http.changes(),
        http,
        options,
        commands,
        state: State {
            is_enabled: false,
            is_online: true,
            stage: Stage::Idle,
            pending_action_ms: None,
        },
        attempt: 0,
        epoch,
        session_epoch: 0,
    };
    loop {
        if !context.state.is_wanted() {
            context.attempt = 0;
            match context.commands.recv().await {
                Some(command) => {
                    context.state.apply(command);
                    continue;
                }
                None => return,
            }
        }
        let outcome = context.run_session().await;
        context.state.stage = Stage::Idle;
        match outcome {
            Outcome::Shutdown => return,
            Outcome::Disconnect | Outcome::Restart => context.attempt = 0,
            Outcome::Retry => {
                let delay = context
                    .options
                    .backoff
                    .delay(context.attempt, random_unit());
                context.attempt = context.attempt.saturating_add(1);
                match context.await_or_interrupt(tokio::time::sleep(delay)).await {
                    Err(Interrupt::Shutdown) => return,
                    Err(Interrupt::Disconnect | Interrupt::Restart) => context.attempt = 0,
                    Ok(()) => {}
                }
            }
        }
    }
}

pub(super) async fn open(
    http: ProxiedHttp,
    url: String,
    timeout: std::time::Duration,
) -> Result<WebSocketStream<BoxedStream>, String> {
    let handshake = async {
        let stream = http.connect_stream(&url).await.map_err(|e| e.to_string())?;
        let (socket, _) = tokio_tungstenite::client_async(url.as_str(), stream)
            .await
            .map_err(|e| e.to_string())?;
        Ok(socket)
    };
    tokio::time::timeout(timeout, handshake)
        .await
        .unwrap_or_else(|_| Err("timed out".into()))
}

impl Context {
    async fn await_or_interrupt<T>(
        &mut self,
        future: impl Future<Output = T>,
    ) -> Result<T, Interrupt> {
        tokio::pin!(future);
        loop {
            tokio::select! {
                value = &mut future => return Ok(value),
                changed = self.plan_changes.changed() => {
                    if changed.is_ok() {
                        return Err(Interrupt::Restart);
                    }
                }
                command = self.commands.recv() => {
                    let Some(command) = command else {
                        return Err(Interrupt::Shutdown);
                    };
                    if let Some(interrupt) = self.state.apply(command) {
                        return Err(interrupt);
                    }
                }
            }
        }
    }

    async fn run_session(&mut self) -> Outcome {
        self.session_epoch = self.epoch.load(Ordering::SeqCst);
        self.plan_changes.mark_unchanged();
        self.state.stage = Stage::AddressRequest;
        let host = self.host.clone();
        let url = match self.await_or_interrupt(host.request_url()).await {
            Ok(Ok(url)) => url,
            Ok(Err(UrlError::Rejected)) => {
                log::warn!("[privileges] the session was rejected, not connecting");
                self.state.is_enabled = false;
                return Outcome::Disconnect;
            }
            Ok(Err(UrlError::Failed(message))) => {
                log::warn!("[privileges] no socket address: {message}");
                return Outcome::Retry;
            }
            Err(interrupt) => return interrupt.into(),
        };
        self.state.stage = Stage::Handshake;
        let open_request = open(self.http.clone(), url, self.options.connect_timeout);
        let mut socket = match self.await_or_interrupt(open_request).await {
            Ok(Ok(socket)) => socket,
            Ok(Err(message)) => {
                log::warn!("[privileges] connection failed: {message}");
                return Outcome::Retry;
            }
            Err(interrupt) => return interrupt.into(),
        };
        self.state.stage = Stage::Open;
        let outcome = self.serve(&mut socket).await;
        let _ = tokio::time::timeout(CLOSE_TIMEOUT, socket.close(None)).await;
        outcome
    }

    async fn serve(&mut self, socket: &mut WebSocketStream<BoxedStream>) -> Outcome {
        let period = self.options.ping_interval;
        let mut pings = interval_at(Instant::now() + period, period);
        let mut is_awaiting_pong = false;
        let mut unsent_action_ms = self.state.pending_action_ms.take();
        loop {
            let fresh_since = now_ms().saturating_sub(MAX_ACTION_AGE_MS);
            if let Some(started_at_ms) = unsent_action_ms.take().filter(|at| *at >= fresh_since) {
                let text = build_user_action(&self.options.display_name, started_at_ms);
                if !self.deliver(socket, Message::text(text)).await {
                    self.state.pending_action_ms = Some(started_at_ms);
                    return Outcome::Retry;
                }
            }
            tokio::select! {
                _ = pings.tick() => {
                    if is_awaiting_pong {
                        log::warn!("[privileges] the socket stopped answering");
                        return Outcome::Retry;
                    }
                    is_awaiting_pong = true;
                    if !self.deliver(socket, Message::Ping(Bytes::new())).await {
                        return Outcome::Retry;
                    }
                }
                message = socket.next() => {
                    is_awaiting_pong = false;
                    match message {
                        Some(Ok(Message::Text(text))) => {
                            if self.handle_text(text.as_str()) {
                                return Outcome::Retry;
                            }
                        }
                        Some(Ok(Message::Pong(_))) => self.attempt = 0,
                        Some(Ok(Message::Close(_))) | None => return Outcome::Retry,
                        Some(Ok(_)) => {}
                        Some(Err(e)) => {
                            log::warn!("[privileges] socket failed: {e}");
                            return Outcome::Retry;
                        }
                    }
                }
                changed = self.plan_changes.changed() => {
                    if changed.is_ok() {
                        return Outcome::Restart;
                    }
                }
                command = self.commands.recv() => {
                    let Some(command) = command else {
                        return Outcome::Shutdown;
                    };
                    if let Some(interrupt) = self.state.apply(command) {
                        return interrupt.into();
                    }
                    unsent_action_ms = self.state.pending_action_ms.take();
                }
            }
        }
    }

    async fn deliver(&self, socket: &mut WebSocketStream<BoxedStream>, message: Message) -> bool {
        match tokio::time::timeout(SEND_TIMEOUT, socket.send(message)).await {
            Ok(Ok(())) => true,
            Ok(Err(e)) => {
                log::warn!("[privileges] send failed: {e}");
                false
            }
            Err(_) => {
                log::warn!("[privileges] send timed out");
                false
            }
        }
    }

    fn handle_text(&self, text: &str) -> bool {
        match parse(text) {
            Incoming::Reconnect => true,
            Incoming::Takeover {
                session_id,
                device,
                started_at_ms,
            } => {
                let is_own = session_id.is_some() && session_id == self.host.session_id();
                if !is_own {
                    self.host.on_revoked(TakeoverNotice {
                        device,
                        started_at_ms,
                        epoch: self.session_epoch,
                    });
                }
                false
            }
            Incoming::Unrecognized => false,
        }
    }
}

impl From<Interrupt> for Outcome {
    fn from(interrupt: Interrupt) -> Self {
        match interrupt {
            Interrupt::Shutdown => Outcome::Shutdown,
            Interrupt::Disconnect => Outcome::Disconnect,
            Interrupt::Restart => Outcome::Restart,
        }
    }
}
