mod chain;
mod lrclib;
mod matching;
mod netease;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use sone_net::proxy::{HostCaps, ProxyPlan};
use sone_net::proxy_http::ProxiedHttp;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::{LrcLine, Lyrics, TrackQuery};

pub(super) struct Reply {
    pub status: u16,
    pub body: String,
    pub delay: Duration,
}

impl Reply {
    pub fn json(status: u16, body: &str) -> Self {
        Self {
            status,
            body: body.to_string(),
            delay: Duration::ZERO,
        }
    }

    pub fn delayed(delay: Duration) -> Self {
        Self {
            delay,
            ..Self::json(200, "{}")
        }
    }
}

pub(super) struct FakeServer {
    pub url: String,
    pub requests: Arc<Mutex<Vec<String>>>,
}

impl FakeServer {
    pub async fn start(route: impl Fn(&str) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let route = Arc::new(route);
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let (seen, route) = (seen.clone(), route.clone());
                tokio::spawn(async move {
                    let mut buffer = vec![0u8; 8192];
                    let count = socket.read(&mut buffer).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&buffer[..count]).to_string();
                    let target = request.split_whitespace().nth(1).unwrap_or("").to_string();
                    seen.lock().unwrap().push(target.clone());
                    let reply = route(&target);
                    tokio::time::sleep(reply.delay).await;
                    let response = format!(
                        "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        reply.status,
                        reply.body.len(),
                        reply.body
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                });
            }
        });
        Self { url, requests }
    }

    pub fn paths(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

pub(super) fn make_http() -> ProxiedHttp {
    ProxiedHttp::from_plan(&ProxyPlan::Direct, &HostCaps::assume_all_present())
}

pub(super) fn make_query(title: &str, artist: &str, duration_secs: u32) -> TrackQuery {
    TrackQuery {
        track_id: 7,
        title: title.into(),
        artist: artist.into(),
        album: Some("Album".into()),
        duration_secs,
        isrc: None,
    }
}

pub(super) fn make_synced(provider: &str) -> Lyrics {
    Lyrics {
        provider: Some(provider.into()),
        lines: vec![LrcLine::new(1., "line")],
        ..Lyrics::default()
    }
}

pub(super) fn make_plain(provider: &str) -> Lyrics {
    Lyrics {
        provider: Some(provider.into()),
        text: Some("plain text".into()),
        ..Lyrics::default()
    }
}

pub(super) fn make_words(provider: &str) -> Lyrics {
    let mut line = LrcLine::new(1., "one two");
    line.words = vec![
        super::LrcWord {
            time_secs: 1.,
            text: "one ".into(),
        },
        super::LrcWord {
            time_secs: 1.5,
            text: "two".into(),
        },
    ];
    Lyrics {
        provider: Some(provider.into()),
        lines: vec![line],
        ..Lyrics::default()
    }
}
