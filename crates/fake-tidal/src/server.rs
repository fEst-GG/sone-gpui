use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::body::{to_bytes, Body};
use axum::http::{Request, Response};
use axum::Router;
use serde_json::json;
use tokio::sync::{oneshot, watch, Barrier};

use crate::collection::{FakeState, Reply};
use crate::fault::{Fault, PendingFault};
use crate::request::{parse_pairs, FakeRequest};

const MAX_BODY_BYTES: usize = 1 << 20;

#[derive(Clone, Default)]
struct Shared {
    state: Arc<Mutex<FakeState>>,
    requests: Arc<Mutex<Vec<FakeRequest>>>,
    faults: Arc<Mutex<Vec<PendingFault>>>,
    unauthorized_barrier: Arc<Mutex<Option<Arc<Barrier>>>>,
    held_replies: Arc<Mutex<Vec<PendingHold>>>,
    arrivals: Arc<watch::Sender<usize>>,
}

struct PendingHold {
    method: String,
    path_part: String,
    release_signal: oneshot::Receiver<()>,
}

pub struct HeldReply(oneshot::Sender<()>);

impl HeldReply {
    pub fn release(self) {
        let _ = self.0.send(());
    }
}

pub struct FakeTidal {
    origin: String,
    shared: Shared,
    shutdown: Option<oneshot::Sender<()>>,
}

impl FakeTidal {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("no loopback port");
        let origin = format!("http://{}", listener.local_addr().expect("no address"));
        let shared = Shared::default();
        let router = Router::new().fallback({
            let shared = shared.clone();
            move |request: Request<Body>| handle(shared.clone(), request)
        });
        let (shutdown, stop_signal) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let server = axum::serve(listener, router);
            tokio::select! {
                result = async { server.await } => result.expect("the fake server stopped"),
                _ = stop_signal => {}
            }
        });
        Self {
            origin,
            shared,
            shutdown: Some(shutdown),
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    pub fn state(&self) -> MutexGuard<'_, FakeState> {
        lock(&self.shared.state)
    }

    pub fn requests(&self) -> Vec<FakeRequest> {
        lock(&self.shared.requests).clone()
    }

    pub fn requests_to(&self, method: &str, path_part: &str) -> Vec<FakeRequest> {
        self.requests()
            .into_iter()
            .filter(|r| r.method == method && r.path.contains(path_part))
            .collect()
    }

    pub fn clear_requests(&self) {
        lock(&self.shared.requests).clear();
    }

    pub fn fail_next(&self, method: &str, path_part: &str, fault: Fault) {
        lock(&self.shared.faults).push(PendingFault {
            method: method.into(),
            path_part: path_part.into(),
            fault,
        });
    }

    pub async fn wait_for_request(&self, method: &str, path_part: &str) {
        let mut arrivals = self.shared.arrivals.subscribe();
        while self.requests_to(method, path_part).is_empty() {
            arrivals.changed().await.expect("the fake server is gone");
        }
    }

    pub async fn release_unauthorized(&self) {
        let barrier = lock(&self.shared.unauthorized_barrier).clone();
        if let Some(barrier) = barrier {
            barrier.wait().await;
        }
    }

    pub fn hold_next(&self, method: &str, path_part: &str) -> HeldReply {
        let (sender, receiver) = oneshot::channel();
        lock(&self.shared.held_replies).push(PendingHold {
            method: method.into(),
            path_part: path_part.into(),
            release_signal: receiver,
        });
        HeldReply(sender)
    }

    pub fn held_count(&self) -> usize {
        lock(&self.shared.held_replies).len()
    }

    pub fn hold_unauthorized_until(&self, request_count: usize) {
        *lock(&self.shared.unauthorized_barrier) = Some(Arc::new(Barrier::new(request_count)));
    }
}

impl Drop for FakeTidal {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

async fn handle(shared: Shared, request: Request<Body>) -> Response<Body> {
    let request = read_request(request).await;
    lock(&shared.requests).push(request.clone());
    shared.arrivals.send_modify(|count| *count += 1);
    if request.path.starts_with("/auth/") {
        return match take_fault(&shared, &request) {
            Some(Fault::Status(status, body)) => respond(Reply::text(status, body)),
            Some(Fault::DropBeforeApply | Fault::DropAfterApply) => drop_connection(),
            None => respond(lock(&shared.state).refresh_tokens(&request)),
        };
    }
    let is_authorized = {
        let state = lock(&shared.state);
        request.header("authorization") == Some(&format!("Bearer {}", state.access_token))
    };
    if !is_authorized {
        let barrier = lock(&shared.unauthorized_barrier).clone();
        if let Some(barrier) = barrier {
            barrier.wait().await;
        }
        return respond(Reply::error(
            401,
            json!({ "status": 401, "subStatus": 11003 }),
        ));
    }
    if request.method != "GET" {
        wait_for_release(&shared, &request).await;
    }
    match take_fault(&shared, &request) {
        Some(Fault::Status(status, body)) => return respond(Reply::text(status, body)),
        Some(Fault::DropBeforeApply) => return drop_connection(),
        Some(Fault::DropAfterApply) => {
            lock(&shared.state).apply(&request);
            return drop_connection();
        }
        None => {}
    }
    let snapshot = (request.method == "GET").then(|| lock(&shared.state).apply(&request));
    let reply = match snapshot {
        Some(snapshot) => {
            wait_for_release(&shared, &request).await;
            snapshot
        }
        None => lock(&shared.state).apply(&request),
    };
    respond(reply.revalidate(&request))
}

fn take_fault(shared: &Shared, request: &FakeRequest) -> Option<Fault> {
    let mut faults = lock(&shared.faults);
    faults
        .iter()
        .position(|f| f.matches(&request.method, &request.path))
        .map(|position| faults.remove(position).fault)
}

async fn wait_for_release(shared: &Shared, request: &FakeRequest) {
    let hold = {
        let mut holds = lock(&shared.held_replies);
        holds
            .iter()
            .position(|hold| {
                hold.method == request.method && request.path.contains(&hold.path_part)
            })
            .map(|position| holds.remove(position))
    };
    if let Some(hold) = hold {
        let _ = hold.release_signal.await;
    }
}

async fn read_request(request: Request<Body>) -> FakeRequest {
    let (parts, body) = request.into_parts();
    let body = to_bytes(body, MAX_BODY_BYTES).await.unwrap_or_default();
    let headers: HashMap<String, String> = parts
        .headers
        .iter()
        .filter_map(|(name, value)| Some((name.to_string(), value.to_str().ok()?.to_string())))
        .collect();
    FakeRequest {
        method: parts.method.to_string(),
        path: parts.uri.path().to_string(),
        query: parse_pairs(parts.uri.query().unwrap_or_default()),
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

fn respond(reply: Reply) -> Response<Body> {
    let mut response = Response::builder().status(reply.status);
    if let Some(etag) = reply.etag {
        response = response.header("etag", etag);
    }
    response
        .body(Body::from(reply.body))
        .expect("the reply is valid HTTP")
}

fn drop_connection() -> Response<Body> {
    std::panic::resume_unwind(Box::new("the connection is dropped on purpose"))
}
