use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fake_tidal::{FakeSocket, FakeTidal};
use sone_net::proxy::{plan, HostCaps, ProxyPlan};
use sone_net::proxy_http::ProxiedHttp;
use sone_net::{ProxySettings, ProxyType};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::{watch, Notify};

use super::message::{parse, Incoming};
use super::*;

const OWN_SESSION: &str = "own-session";

struct TestHost {
    url: String,
    replies: Mutex<VecDeque<Result<String, UrlError>>>,
    gate: Option<Notify>,
    requests: watch::Sender<usize>,
    revoked: UnboundedSender<TakeoverNotice>,
}

#[async_trait]
impl PrivilegesHost for TestHost {
    async fn request_url(&self) -> Result<String, UrlError> {
        self.requests.send_modify(|count| *count += 1);
        if let Some(gate) = &self.gate {
            gate.notified().await;
        }
        let reply = self.replies.lock().unwrap().pop_front();
        reply.unwrap_or_else(|| Ok(self.url.clone()))
    }

    fn session_id(&self) -> Option<String> {
        Some(OWN_SESSION.into())
    }

    fn on_revoked(&self, notice: TakeoverNotice) {
        let _ = self.revoked.send(notice);
    }
}

struct Fixture {
    _server: FakeTidal,
    host: Arc<TestHost>,
    revoked: UnboundedReceiver<TakeoverNotice>,
    privileges: StreamingPrivileges,
    socket: FakeSocket,
}

impl Fixture {
    async fn start() -> Self {
        Self::with_backoff(
            Backoff::fast(),
            |_| {},
            false,
            ProxiedHttp::from_plan(&ProxyPlan::Direct, &make_caps()),
        )
        .await
    }

    async fn with_backoff(
        backoff: Backoff,
        prepare: impl FnOnce(&TestHost),
        is_gated: bool,
        http: ProxiedHttp,
    ) -> Self {
        let options = PrivilegesOptions {
            backoff,
            ..PrivilegesOptions::default()
        };
        Self::build(options, prepare, is_gated, http).await
    }

    async fn build(
        options: PrivilegesOptions,
        prepare: impl FnOnce(&TestHost),
        is_gated: bool,
        http: ProxiedHttp,
    ) -> Self {
        let server = FakeTidal::start().await;
        let socket = server.socket().clone();
        let (revoked_sender, revoked) = unbounded_channel();
        let host = Arc::new(TestHost {
            url: socket.url(),
            replies: Mutex::default(),
            gate: is_gated.then(Notify::new),
            requests: watch::channel(0).0,
            revoked: revoked_sender,
        });
        prepare(&host);
        let privileges =
            StreamingPrivileges::spawn(&Handle::current(), host.clone(), http, options);
        Self {
            _server: server,
            host,
            revoked,
            privileges,
            socket,
        }
    }

    async fn wait_for_requests(&self, total: usize) {
        let mut requests = self.host.requests.subscribe();
        await_within(async {
            while *requests.borrow_and_update() < total {
                requests.changed().await.unwrap();
            }
        })
        .await;
    }

    async fn next_revoked(&mut self) -> Option<String> {
        self.next_notice().await.device
    }

    async fn next_notice(&mut self) -> TakeoverNotice {
        await_within(self.revoked.recv())
            .await
            .expect("the host is gone")
    }
}

use tokio::runtime::Handle;

impl Backoff {
    fn fast() -> Self {
        Self {
            initial: Duration::from_millis(1),
            max: Duration::from_millis(4),
        }
    }
}

fn make_caps() -> HostCaps {
    HostCaps::assume_all_present()
}

async fn await_within<T>(future: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), future)
        .await
        .expect("the awaited event never happened")
}

fn make_takeover(session_id: &str, name: &str) -> String {
    format!(
        r#"{{"type":"PRIVILEGED_SESSION_NOTIFICATION","payload":{{"sessionId":"{session_id}","clientDisplayName":"{name}","startedAt":1}}}}"#
    )
}

fn make_direct_http() -> ProxiedHttp {
    ProxiedHttp::from_plan(&ProxyPlan::Direct, &make_caps())
}

fn make_quick_options() -> PrivilegesOptions {
    PrivilegesOptions {
        backoff: Backoff::fast(),
        connect_timeout: Duration::from_millis(30),
        ping_interval: Duration::from_millis(10),
        ..PrivilegesOptions::default()
    }
}

mod connection;
mod messages;
mod resilience;
