mod actor;
mod backoff;
mod message;
mod state;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use sone_net::proxy_http::ProxiedHttp;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

pub use backoff::Backoff;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlError {
    Rejected,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeoverNotice {
    pub device: Option<String>,
    pub started_at_ms: Option<u64>,
    pub epoch: u64,
}

#[async_trait]
pub trait PrivilegesHost: Send + Sync + 'static {
    async fn request_url(&self) -> Result<String, UrlError>;
    fn session_id(&self) -> Option<String>;
    fn on_revoked(&self, notice: TakeoverNotice);
}

#[derive(Debug, Clone)]
pub struct PrivilegesOptions {
    pub backoff: Backoff,
    pub display_name: String,
    pub connect_timeout: Duration,
    pub ping_interval: Duration,
}

impl Default for PrivilegesOptions {
    fn default() -> Self {
        Self {
            backoff: Backoff::default(),
            display_name: "SONE".into(),
            connect_timeout: Duration::from_secs(15),
            ping_interval: Duration::from_secs(30),
        }
    }
}

#[derive(Debug)]
pub(crate) enum Command {
    Connect,
    Disconnect,
    TokensRefreshed,
    SetOnline(bool),
    UserAction { started_at_ms: u64 },
}

#[derive(Clone)]
pub struct StreamingPrivileges {
    commands: UnboundedSender<Command>,
    epoch: Arc<AtomicU64>,
}

impl StreamingPrivileges {
    pub fn spawn(
        runtime: &Handle,
        host: Arc<dyn PrivilegesHost>,
        http: ProxiedHttp,
        options: PrivilegesOptions,
    ) -> Self {
        let (commands, receiver) = unbounded_channel();
        let epoch = Arc::new(AtomicU64::new(0));
        runtime.spawn(actor::run(host, http, options, receiver, epoch.clone()));
        Self { commands, epoch }
    }

    pub fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    pub fn connect(&self) {
        self.send(Command::Connect);
    }

    pub fn disconnect(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        self.send(Command::Disconnect);
    }

    pub fn notify_tokens_refreshed(&self) {
        self.send(Command::TokensRefreshed);
    }

    pub fn set_online(&self, is_online: bool) {
        self.send(Command::SetOnline(is_online));
    }

    pub fn notify_user_action(&self) {
        self.send(Command::UserAction {
            started_at_ms: message::now_ms(),
        });
    }

    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
}
