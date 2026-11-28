use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

use super::{
    OverlayConfig, OverlayHub, OverlayServer, OverlayService, OverlayStatus, OverlayTrack,
};

const DEADLINE: Duration = Duration::from_secs(5);

fn make_track(title: &str) -> OverlayTrack {
    OverlayTrack {
        title: title.into(),
        artist: "Artist".into(),
        album: Some("Album".into()),
        cover_url: Some("https://resources.tidal.com/images/a/b/640x640.jpg".into()),
        is_playing: true,
        position_seconds: 12.,
        duration_seconds: 200.,
        quality: "16-BIT 44.1KHZ FLAC".into(),
    }
}

async fn start() -> (Arc<OverlayHub>, OverlayServer) {
    let hub = Arc::new(OverlayHub::new());
    let server = OverlayServer::start(hub.clone(), "127.0.0.1", 0)
        .await
        .unwrap();
    (hub, server)
}

fn port_of(server: &OverlayServer) -> u16 {
    let url = server.url();
    let authority = url
        .trim_start_matches("http://")
        .trim_end_matches("/overlay");
    authority.rsplit(':').next().unwrap().parse().unwrap()
}

async fn open(server: &OverlayServer, path: &str) -> TcpStream {
    let mut stream = TcpStream::connect(("127.0.0.1", port_of(server)))
        .await
        .unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    stream
}

async fn fetch(server: &OverlayServer, path: &str) -> String {
    let mut stream = open(server, path).await;
    let mut response = String::new();
    timeout(DEADLINE, stream.read_to_string(&mut response))
        .await
        .unwrap()
        .unwrap();
    response
}

async fn read_until(stream: &mut TcpStream, needle: &str) -> String {
    let mut received = String::new();
    let mut buffer = [0u8; 1024];
    while !received.contains(needle) {
        let count = timeout(DEADLINE, stream.read(&mut buffer))
            .await
            .unwrap()
            .unwrap();
        assert_ne!(count, 0, "the stream ended before {needle:?}: {received}");
        received.push_str(&String::from_utf8_lossy(&buffer[..count]));
    }
    received
}

async fn next_status(statuses: &mut UnboundedReceiver<OverlayStatus>) -> OverlayStatus {
    timeout(DEADLINE, statuses.recv()).await.unwrap().unwrap()
}

#[tokio::test]
async fn the_page_is_served_as_html() {
    let (_hub, server) = start().await;

    let response = fetch(&server, "/overlay").await;

    assert!(response.starts_with("HTTP/1.1 200"));
    assert!(response.to_lowercase().contains("content-type: text/html"));
    assert!(response.contains("<title>SONE Overlay</title>"));
    server.shutdown().await;
}

#[tokio::test]
async fn the_state_reflects_the_track_the_hub_holds() {
    let (hub, server) = start().await;
    assert!(fetch(&server, "/overlay/state")
        .await
        .contains(r#""title":"""#));

    hub.set_track(Some(make_track("Song")));
    let response = fetch(&server, "/overlay/state").await;

    let body = response.split("\r\n\r\n").nth(1).unwrap();
    let state: OverlayTrack = serde_json::from_str(body).unwrap();
    assert_eq!(state, make_track("Song"));
    assert!(body.contains(r#""coverUrl""#) && body.contains(r#""positionSeconds":12.0"#));
    server.shutdown().await;
}

#[tokio::test]
async fn the_events_stream_pushes_each_state_change() {
    let (hub, server) = start().await;
    let mut events = open(&server, "/overlay/events").await;
    read_until(&mut events, "200").await;

    hub.set_track(Some(make_track("First")));
    let received = read_until(&mut events, r#""title":"First""#).await;
    assert!(received.contains("event: state"));
    hub.set_track(None);
    read_until(&mut events, r#""title":"""#).await;
    server.shutdown().await;
}

#[tokio::test]
async fn the_theme_is_the_default_until_one_is_published() {
    let (hub, server) = start().await;
    let defaults = fetch(&server, "/overlay/theme.css").await;
    assert!(defaults.to_lowercase().contains("content-type: text/css"));
    assert!(defaults.contains("--th-accent: #00FFFF"));

    let mut events = open(&server, "/overlay/events").await;
    read_until(&mut events, "200").await;
    hub.set_theme_css(":root { --th-accent: #A855F7; }".into());

    let received = read_until(&mut events, "event: theme").await;
    assert!(received.contains("data: reload"));
    let custom = fetch(&server, "/overlay/theme.css").await;
    assert!(custom.contains("--th-accent: #A855F7") && !custom.contains("#00FFFF"));
    server.shutdown().await;
}

#[tokio::test]
async fn shutdown_disconnects_the_event_clients_and_frees_the_port() {
    let (_hub, server) = start().await;
    let port = port_of(&server);
    let mut events = open(&server, "/overlay/events").await;
    read_until(&mut events, "200").await;

    timeout(DEADLINE, server.shutdown()).await.unwrap();

    let mut rest = Vec::new();
    timeout(DEADLINE, events.read_to_end(&mut rest))
        .await
        .unwrap()
        .ok();
    let rebound = OverlayServer::start(Arc::new(OverlayHub::new()), "127.0.0.1", port).await;
    assert!(rebound.is_ok());
    rebound.unwrap().shutdown().await;
}

#[tokio::test]
async fn an_ipv6_host_binds_with_or_without_brackets() {
    for host in ["::1", "[::1]"] {
        let server = OverlayServer::start(Arc::new(OverlayHub::new()), host, 0)
            .await
            .unwrap();
        assert!(server.url().starts_with("http://[::1]:"));
        server.shutdown().await;
    }
}

#[tokio::test]
async fn a_wildcard_host_is_shown_as_loopback() {
    let server = OverlayServer::start(Arc::new(OverlayHub::new()), "0.0.0.0", 0)
        .await
        .unwrap();

    assert!(server.url().starts_with("http://127.0.0.1:"));
    server.shutdown().await;
}

#[tokio::test]
async fn a_busy_port_and_a_bad_host_are_reported() {
    let (_hub, server) = start().await;
    let port = port_of(&server);

    let busy = OverlayServer::start(Arc::new(OverlayHub::new()), "127.0.0.1", port).await;
    let invalid = OverlayServer::start(Arc::new(OverlayHub::new()), "not a host", 0).await;

    assert_eq!(busy.err(), Some(format!("Port {port} is already in use")));
    assert_eq!(
        invalid.err(),
        Some("Invalid host address: not a host".into())
    );
    server.shutdown().await;
}

#[tokio::test]
async fn the_service_follows_its_configuration_and_reports_failures() {
    let (service, mut statuses) = OverlayService::spawn(&tokio::runtime::Handle::current());
    let config = |port| {
        Some(OverlayConfig {
            host: "127.0.0.1".into(),
            port,
        })
    };

    service.configure(config(0));
    let OverlayStatus::Running { url } = next_status(&mut statuses).await else {
        panic!("the service did not start");
    };
    let port: u16 = url
        .trim_start_matches("http://127.0.0.1:")
        .trim_end_matches("/overlay")
        .parse()
        .unwrap();
    service.configure(None);
    assert_eq!(next_status(&mut statuses).await, OverlayStatus::Stopped);
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());

    let blocker = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let busy_port = blocker.local_addr().unwrap().port();
    service.configure(config(busy_port));
    assert_eq!(
        next_status(&mut statuses).await,
        OverlayStatus::Failed {
            message: format!("Port {busy_port} is already in use")
        }
    );
    timeout(DEADLINE, service.quit()).await.unwrap().unwrap();
}
