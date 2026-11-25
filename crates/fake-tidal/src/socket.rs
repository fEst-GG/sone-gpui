use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

#[derive(Clone, Debug)]
enum Order {
    Send(String),
    Ping,
    Close,
    Stall,
}

#[derive(Clone)]
pub struct FakeSocket {
    address: String,
    orders: broadcast::Sender<Order>,
    received: Arc<Mutex<Vec<String>>>,
    accepted_total: Arc<watch::Sender<usize>>,
    closed_total: Arc<watch::Sender<usize>>,
    pong_total: Arc<watch::Sender<usize>>,
    is_refusing: Arc<AtomicBool>,
    arrivals: Arc<watch::Sender<usize>>,
}

impl FakeSocket {
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("no loopback port");
        let socket = Self {
            address: listener.local_addr().expect("no address").to_string(),
            orders: broadcast::channel(64).0,
            received: Arc::default(),
            accepted_total: Arc::new(watch::channel(0).0),
            closed_total: Arc::new(watch::channel(0).0),
            pong_total: Arc::new(watch::channel(0).0),
            is_refusing: Arc::default(),
            arrivals: Arc::new(watch::channel(0).0),
        };
        tokio::spawn(socket.clone().accept_loop(listener));
        socket
    }

    pub fn url(&self) -> String {
        format!("ws://{}/", self.address)
    }

    pub fn send(&self, text: &str) {
        let _ = self.orders.send(Order::Send(text.to_string()));
    }

    pub fn ping_connections(&self) {
        let _ = self.orders.send(Order::Ping);
    }

    pub fn close_connections(&self) {
        let _ = self.orders.send(Order::Close);
    }

    pub fn stall_connections(&self) {
        let _ = self.orders.send(Order::Stall);
    }

    pub fn close_new_connections(&self, is_refusing: bool) {
        self.is_refusing.store(is_refusing, Ordering::SeqCst);
    }

    pub fn messages(&self) -> Vec<String> {
        self.received
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn connection_count(&self) -> usize {
        *self.accepted_total.borrow()
    }

    pub fn closed_count(&self) -> usize {
        *self.closed_total.borrow()
    }

    pub fn pong_count(&self) -> usize {
        *self.pong_total.borrow()
    }

    pub async fn wait_for_connections(&self, total: usize) {
        let mut accepted_total = self.accepted_total.subscribe();
        while *accepted_total.borrow_and_update() < total {
            accepted_total
                .changed()
                .await
                .expect("the fake socket is gone");
        }
    }

    pub async fn wait_for_closed(&self, total: usize) {
        let mut closed_total = self.closed_total.subscribe();
        while *closed_total.borrow_and_update() < total {
            closed_total
                .changed()
                .await
                .expect("the fake socket is gone");
        }
    }

    pub async fn wait_for_messages(&self, total: usize) {
        let mut arrivals = self.arrivals.subscribe();
        while self.messages().len() < total {
            arrivals.changed().await.expect("the fake socket is gone");
        }
    }

    async fn accept_loop(self, listener: TcpListener) {
        while let Ok((stream, _)) = listener.accept().await {
            let orders = self.orders.subscribe();
            tokio::spawn(self.clone().serve(stream, orders));
        }
    }

    async fn serve(self, stream: TcpStream, mut orders: broadcast::Receiver<Order>) {
        let Ok(mut socket) = tokio_tungstenite::accept_async(stream).await else {
            return;
        };
        self.accepted_total.send_modify(|count| *count += 1);
        if self.is_refusing.load(Ordering::SeqCst) {
            let _ = socket.close(None).await;
        } else {
            self.exchange(&mut socket, &mut orders).await;
        }
        self.closed_total.send_modify(|count| *count += 1);
    }

    async fn exchange(
        &self,
        socket: &mut WebSocketStream<TcpStream>,
        orders: &mut broadcast::Receiver<Order>,
    ) {
        loop {
            tokio::select! {
                order = orders.recv() => match order {
                    Ok(Order::Send(text)) => {
                        if socket.send(Message::text(text)).await.is_err() {
                            return;
                        }
                    }
                    Ok(Order::Ping) => {
                        if socket.send(Message::Ping(Default::default())).await.is_err() {
                            return;
                        }
                    }
                    Ok(Order::Stall) => std::future::pending().await,
                    Ok(Order::Close) | Err(_) => {
                        let _ = socket.close(None).await;
                        return;
                    }
                },
                message = socket.next() => match message {
                    Some(Ok(Message::Text(text))) => {
                        self.received
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push(text.to_string());
                        self.arrivals.send_modify(|count| *count += 1);
                    }
                    Some(Ok(Message::Pong(_))) => self.pong_total.send_modify(|count| *count += 1),
                    Some(Ok(_)) => {}
                    _ => return,
                },
            }
        }
    }
}
