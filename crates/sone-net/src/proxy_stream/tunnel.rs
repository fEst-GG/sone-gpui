use std::net::IpAddr;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::{split_authority, ConnectError, Target};
use crate::proxy::Creds;

pub(super) async fn dial(host: &str, port: u16) -> Result<TcpStream, ConnectError> {
    TcpStream::connect((host, port))
        .await
        .map_err(|e| ConnectError::Failed(format!("{host}:{port}: {e}")))
}

pub(super) async fn tunnel(
    uri: &str,
    creds: Option<&Creds>,
    target: &Target,
) -> Result<TcpStream, ConnectError> {
    let bad_address = || ConnectError::BadUrl;
    let (scheme, authority) = uri.split_once("://").ok_or_else(bad_address)?;
    if !matches!(scheme, "http" | "socks5" | "socks5h") {
        return Err(bad_address());
    }
    let (host, port) = split_authority(authority).ok_or_else(bad_address)?;
    let mut stream = dial(&host, port.ok_or_else(bad_address)?).await?;
    match scheme {
        "http" => connect_http(&mut stream, creds, target).await?,
        _ => connect_socks5(&mut stream, creds, target).await?,
    }
    Ok(stream)
}

async fn connect_http(
    stream: &mut TcpStream,
    creds: Option<&Creds>,
    target: &Target,
) -> Result<(), ConnectError> {
    let authority = if target.host.contains(':') {
        format!("[{}]:{}", target.host, target.port)
    } else {
        format!("{}:{}", target.host, target.port)
    };
    let mut request = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n");
    if let Some(creds) = creds {
        let token = STANDARD.encode(format!("{}:{}", creds.user, creds.pass));
        request.push_str(&format!("Proxy-Authorization: Basic {token}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await?;

    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 8192 {
            return Err(ConnectError::Failed("the proxy's reply is too long".into()));
        }
        stream.read_exact(&mut byte).await?;
        head.push(byte[0]);
    }
    let status_line = head.split(|b| *b == b'\r').next().unwrap_or_default();
    let status_line = String::from_utf8_lossy(status_line);
    match status_line.split(' ').nth(1) {
        Some("200") => Ok(()),
        _ => Err(ConnectError::Failed(format!(
            "the proxy refused the tunnel: {status_line}"
        ))),
    }
}

async fn connect_socks5(
    stream: &mut TcpStream,
    creds: Option<&Creds>,
    target: &Target,
) -> Result<(), ConnectError> {
    let methods: &[u8] = if creds.is_some() {
        &[0x05, 0x02, 0x00, 0x02]
    } else {
        &[0x05, 0x01, 0x00]
    };
    stream.write_all(methods).await?;
    let mut choice = [0u8; 2];
    stream.read_exact(&mut choice).await?;
    match (choice, creds) {
        ([0x05, 0x00], _) => {}
        ([0x05, 0x02], Some(creds)) => authenticate_socks5(stream, creds).await?,
        _ => {
            return Err(ConnectError::Failed(
                "the SOCKS5 proxy accepts no usable login method".into(),
            ))
        }
    }

    let mut request = vec![0x05, 0x01, 0x00];
    match target.host.parse::<IpAddr>() {
        Ok(IpAddr::V4(address)) => {
            request.push(0x01);
            request.extend_from_slice(&address.octets());
        }
        Ok(IpAddr::V6(address)) => {
            request.push(0x04);
            request.extend_from_slice(&address.octets());
        }
        Err(_) => {
            let host = target.host.as_bytes();
            let length = u8::try_from(host.len())
                .map_err(|_| ConnectError::Failed("the host name is too long".into()))?;
            request.extend_from_slice(&[0x03, length]);
            request.extend_from_slice(host);
        }
    }
    request.extend_from_slice(&target.port.to_be_bytes());
    stream.write_all(&request).await?;

    let mut reply = [0u8; 4];
    stream.read_exact(&mut reply).await?;
    if reply[0] != 0x05 || reply[1] != 0x00 {
        return Err(ConnectError::Failed(format!(
            "the SOCKS5 proxy replied {}",
            reply[1]
        )));
    }
    let address_length = match reply[3] {
        0x01 => 4,
        0x04 => 16,
        0x03 => {
            let mut length = [0u8; 1];
            stream.read_exact(&mut length).await?;
            usize::from(length[0])
        }
        _ => {
            return Err(ConnectError::Failed(
                "the SOCKS5 proxy sent an unknown address type".into(),
            ))
        }
    };
    let mut bound = vec![0u8; address_length + 2];
    stream.read_exact(&mut bound).await?;
    Ok(())
}

async fn authenticate_socks5(stream: &mut TcpStream, creds: &Creds) -> Result<(), ConnectError> {
    let user = u8::try_from(creds.user.len())
        .map_err(|_| ConnectError::Failed("the proxy user is too long".into()))?;
    let pass = u8::try_from(creds.pass.len())
        .map_err(|_| ConnectError::Failed("the proxy password is too long".into()))?;
    let mut request = vec![0x01, user];
    request.extend_from_slice(creds.user.as_bytes());
    request.push(pass);
    request.extend_from_slice(creds.pass.as_bytes());
    stream.write_all(&request).await?;
    let mut reply = [0u8; 2];
    stream.read_exact(&mut reply).await?;
    match reply[1] {
        0x00 => Ok(()),
        _ => Err(ConnectError::Failed(
            "the SOCKS5 proxy rejected the login".into(),
        )),
    }
}
