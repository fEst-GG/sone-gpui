use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{ready, Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{Instant, Sleep};

const MAX_CONNECTIONS: usize = 16;
const IDLE_TIMEOUT: Duration = match cfg!(test) {
    true => Duration::from_millis(500),
    false => Duration::from_secs(60),
};
const REQUEST_TIMEOUT: Duration = match cfg!(test) {
    true => Duration::from_millis(800),
    false => Duration::from_secs(45),
};
const ACCEPT_RETRY_DELAY: Duration = Duration::from_millis(100);

pub(super) struct CappedListener {
    listener: TcpListener,
    permits: Arc<Semaphore>,
}

impl CappedListener {
    pub(super) fn new(listener: TcpListener) -> Self {
        Self {
            listener,
            permits: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
        }
    }
}

impl axum::serve::Listener for CappedListener {
    type Io = CappedStream;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            let (stream, address) = match self.listener.accept().await {
                Ok(accepted) => accepted,
                Err(error) => {
                    log::warn!("[mcp] accept failed: {error}");
                    tokio::time::sleep(ACCEPT_RETRY_DELAY).await;
                    continue;
                }
            };
            let Ok(permit) = self.permits.clone().try_acquire_owned() else {
                drop(stream);
                continue;
            };
            let stream = CappedStream {
                _permit: permit,
                stream,
                deadline: Box::pin(tokio::time::sleep(IDLE_TIMEOUT)),
                is_request_open: false,
            };
            return (stream, address);
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.listener.local_addr()
    }
}

pub(super) struct CappedStream {
    _permit: OwnedSemaphorePermit,
    stream: TcpStream,
    deadline: Pin<Box<Sleep>>,
    is_request_open: bool,
}

impl CappedStream {
    fn open_request(&mut self) {
        if self.is_request_open {
            return;
        }
        self.is_request_open = true;
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        self.deadline.as_mut().reset(deadline);
    }

    fn close_request(&mut self) {
        self.is_request_open = false;
        let deadline = Instant::now() + IDLE_TIMEOUT;
        self.deadline.as_mut().reset(deadline);
    }

    fn poll_deadline<T>(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<T>> {
        ready!(self.deadline.as_mut().poll(cx));
        Poll::Ready(Err(io::ErrorKind::TimedOut.into()))
    }
}

impl AsyncRead for CappedStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let filled_length = buffer.filled().len();
        if let Poll::Ready(result) = Pin::new(&mut self.stream).poll_read(cx, buffer) {
            if buffer.filled().len() > filled_length {
                self.open_request();
            }
            return Poll::Ready(result);
        }
        self.poll_deadline(cx)
    }
}

impl AsyncWrite for CappedStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        if let Poll::Ready(written) = Pin::new(&mut self.stream).poll_write(cx, data) {
            self.close_request();
            return Poll::Ready(written);
        }
        self.poll_deadline(cx)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if let Poll::Ready(result) = Pin::new(&mut self.stream).poll_flush(cx) {
            return Poll::Ready(result);
        }
        self.poll_deadline(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if let Poll::Ready(result) = Pin::new(&mut self.stream).poll_shutdown(cx) {
            return Poll::Ready(result);
        }
        self.poll_deadline(cx)
    }
}
