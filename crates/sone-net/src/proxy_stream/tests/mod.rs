use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::system::{parse_proxy, SystemProxy};
use super::*;
use crate::proxy::SystemProxyEnv;
use crate::proxy::{plan, HostCaps};
use crate::{ProxySettings, ProxyType};

fn make_proxy_settings(proxy_type: ProxyType, port: u16, login: bool) -> ProxySettings {
    ProxySettings {
        enabled: true,
        proxy_type,
        host: "127.0.0.1".into(),
        port,
        username: login.then(|| "user".into()),
        password: login.then(|| "secret".into()),
    }
}

fn make_proxied_http(settings: &ProxySettings) -> ProxiedHttp {
    let caps = HostCaps::assume_all_present();
    ProxiedHttp::from_plan(&plan(settings, &caps).unwrap(), &caps)
}

async fn listen() -> (TcpListener, u16) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    (listener, port)
}

async fn read_head(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await.unwrap());
    }
    String::from_utf8(head).unwrap()
}

async fn echo_once(stream: &mut TcpStream) {
    let mut buffer = [0u8; 4];
    stream.read_exact(&mut buffer).await.unwrap();
    stream.write_all(&buffer).await.unwrap();
}

async fn ping(mut stream: BoxedStream) {
    stream.write_all(b"ping").await.unwrap();
    let mut reply = [0u8; 4];
    stream.read_exact(&mut reply).await.unwrap();
    assert_eq!(&reply, b"ping");
}

fn make_system_env(
    http: Option<&str>,
    https: Option<&str>,
    no_proxy: Option<&str>,
) -> SystemProxyEnv<SystemProxy> {
    SystemProxyEnv {
        http: http.and_then(parse_proxy),
        https: https.and_then(parse_proxy),
        no_proxy: no_proxy.map(str::to_string),
    }
}

mod proxies;
mod routes;
mod system_routes;
