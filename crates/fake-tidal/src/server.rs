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
use crate::socket::FakeSocket;

const MAX_BODY_BYTES: usize = 1 << 20;

#[derive(Clone)]
struct ServerContext {
    state: Arc<Mutex<FakeState>>,
    requests: Arc<Mutex<Vec<FakeRequest>>>,
    faults: Arc<Mutex<Vec<PendingFault>>>,
    unauthorized_barrier: Arc<Mutex<Option<Arc<Barrier>>>>,
    held_replies: Arc<Mutex<Vec<PendingHold>>>,
    arrivals: Arc<watch::Sender<usize>>,
    socket: FakeSocket,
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
    context: ServerContext,
    shutdown: Option<oneshot::Sender<()>>,
}

impl FakeTidal {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("no loopback port");
        let origin = format!("http://{}", listener.local_addr().expect("no address"));
        let context = ServerContext {
            state: Arc::default(),
            requests: Arc::default(),
            faults: Arc::default(),
            unauthorized_barrier: Arc::default(),
            held_replies: Arc::default(),
            arrivals: Arc::default(),
            socket: FakeSocket::start().await,
        };
        lock(&context.state).origin = origin.clone();
        lock(&context.state).socket_url = context.socket.url();
        let router = Router::new().fallback({
            let context = context.clone();
            move |request: Request<Body>| handle(context.clone(), request)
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
            context,
            shutdown: Some(shutdown),
        }
    }

    pub fn socket(&self) -> &FakeSocket {
        &self.context.socket
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    pub fn state(&self) -> MutexGuard<'_, FakeState> {
        lock(&self.context.state)
    }

    pub fn requests(&self) -> Vec<FakeRequest> {
        lock(&self.context.requests).clone()
    }

    pub fn requests_to(&self, method: &str, path_part: &str) -> Vec<FakeRequest> {
        self.requests()
            .into_iter()
            .filter(|r| r.method == method && r.target().contains(path_part))
            .collect()
    }

    pub fn requested_offsets(&self, path_part: &str) -> Vec<String> {
        let requests = self.requests_to("GET", path_part);
        let offsets = requests.iter().map(|request| request.query("offset"));
        offsets.map(str::to_string).collect()
    }

    pub fn clear_requests(&self) {
        lock(&self.context.requests).clear();
    }

    pub fn fail_next(&self, method: &str, path_part: &str, fault: Fault) {
        lock(&self.context.faults).push(PendingFault {
            method: method.into(),
            path_part: path_part.into(),
            fault,
            is_repeated: false,
        });
    }

    pub fn fail_every(&self, method: &str, path_part: &str, fault: Fault) {
        lock(&self.context.faults).push(PendingFault {
            method: method.into(),
            path_part: path_part.into(),
            fault,
            is_repeated: true,
        });
    }

    pub async fn wait_for_request(&self, method: &str, path_part: &str) {
        let mut arrivals = self.context.arrivals.subscribe();
        while self.requests_to(method, path_part).is_empty() {
            arrivals.changed().await.expect("the fake server is gone");
        }
    }

    pub async fn release_unauthorized(&self) {
        let barrier = lock(&self.context.unauthorized_barrier).clone();
        if let Some(barrier) = barrier {
            barrier.wait().await;
        }
    }

    pub fn hold_next(&self, method: &str, path_part: &str) -> HeldReply {
        let (sender, receiver) = oneshot::channel();
        lock(&self.context.held_replies).push(PendingHold {
            method: method.into(),
            path_part: path_part.into(),
            release_signal: receiver,
        });
        HeldReply(sender)
    }

    pub fn held_count(&self) -> usize {
        lock(&self.context.held_replies).len()
    }

    pub fn hold_unauthorized_until(&self, request_count: usize) {
        *lock(&self.context.unauthorized_barrier) = Some(Arc::new(Barrier::new(request_count)));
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

async fn handle(context: ServerContext, request: Request<Body>) -> Response<Body> {
    let request = read_request(request).await;
    lock(&context.requests).push(request.clone());
    context.arrivals.send_modify(|count| *count += 1);
    if request.path.starts_with("/auth/") {
        return match take_fault(&context, &request) {
            Some(Fault::Status(status, body)) => {
                wait_for_release(&context, &request).await;
                respond(Reply::text(status, body))
            }
            Some(Fault::DropBeforeApply | Fault::DropAfterApply) => drop_connection(),
            None => respond(lock(&context.state).refresh_tokens(&request)),
        };
    }
    if request.path.starts_with("/media/") {
        return serve_media(&context, &request).await;
    }
    if request.path.starts_with("/images/") {
        return serve_image(&context, &request).await;
    }
    let is_authorized = {
        let state = lock(&context.state);
        request.header("authorization") == Some(&format!("Bearer {}", state.access_token))
    };
    if !is_authorized {
        let barrier = lock(&context.unauthorized_barrier).clone();
        if let Some(barrier) = barrier {
            barrier.wait().await;
        }
        return respond(Reply::error(
            401,
            json!({ "status": 401, "subStatus": 11003 }),
        ));
    }
    if request.method != "GET" {
        wait_for_release(&context, &request).await;
    }
    match take_fault(&context, &request) {
        Some(Fault::Status(status, body)) => {
            if request.method == "GET" {
                wait_for_release(&context, &request).await;
            }
            return respond(Reply::text(status, body));
        }
        Some(Fault::DropBeforeApply) => return drop_connection(),
        Some(Fault::DropAfterApply) => {
            lock(&context.state).apply(&request);
            return drop_connection();
        }
        None => {}
    }
    let snapshot = (request.method == "GET").then(|| lock(&context.state).apply(&request));
    let reply = match snapshot {
        Some(snapshot) => {
            wait_for_release(&context, &request).await;
            snapshot
        }
        None => lock(&context.state).apply(&request),
    };
    respond(reply.revalidate(&request))
}

async fn serve_media(context: &ServerContext, request: &FakeRequest) -> Response<Body> {
    match take_fault(context, request) {
        Some(Fault::Status(status, body)) => return respond(Reply::text(status, body)),
        Some(Fault::DropBeforeApply | Fault::DropAfterApply) => return drop_connection(),
        None => {}
    }
    let reply = lock(&context.state).read_media(request);
    wait_for_release(context, request).await;
    respond(reply)
}

async fn serve_image(context: &ServerContext, request: &FakeRequest) -> Response<Body> {
    match take_fault(context, request) {
        Some(Fault::Status(status, body)) => return respond(Reply::text(status, body)),
        Some(Fault::DropBeforeApply | Fault::DropAfterApply) => return drop_connection(),
        None => {}
    }
    let reply = lock(&context.state).read_image(request);
    wait_for_release(context, request).await;
    respond(reply)
}

fn take_fault(context: &ServerContext, request: &FakeRequest) -> Option<Fault> {
    let mut faults = lock(&context.faults);
    let position = faults
        .iter()
        .position(|f| f.matches(&request.method, &request.target()))?;
    match faults[position].is_repeated {
        true => Some(faults[position].fault.clone()),
        false => Some(faults.remove(position).fault),
    }
}

async fn wait_for_release(context: &ServerContext, request: &FakeRequest) {
    let hold = {
        let mut holds = lock(&context.held_replies);
        holds
            .iter()
            .position(|hold| {
                hold.method == request.method && request.target().contains(&hold.path_part)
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
        raw_query: parts.uri.query().unwrap_or_default().to_string(),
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
