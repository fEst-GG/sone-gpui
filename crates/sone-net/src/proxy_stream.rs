use std::fmt;
use std::net::IpAddr;

use tokio::io::{AsyncRead, AsyncWrite};

use crate::proxy::{BlockReason, Route, SystemProxyEnv};
use crate::proxy_http::ProxiedHttp;

pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

pub type BoxedStream = Box<dyn Stream>;

#[derive(Debug)]
pub enum ConnectError {
    Blocked(BlockReason),
    BadUrl,
    Failed(String),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked(reason) => write!(f, "blocked: {}", reason.cause),
            Self::BadUrl => f.write_str("unusable address"),
            Self::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ConnectError {}

impl From<std::io::Error> for ConnectError {
    fn from(e: std::io::Error) -> Self {
        Self::Failed(e.to_string())
    }
}

pub(super) struct Target {
    pub(super) is_tls: bool,
    pub(super) host: String,
    pub(super) port: u16,
}

impl Target {
    fn parse(url: &str) -> Result<Self, ConnectError> {
        let bad_address = || ConnectError::BadUrl;
        let (scheme, rest) = url.split_once("://").ok_or_else(bad_address)?;
        let is_tls = match scheme {
            "wss" => true,
            "ws" => false,
            _ => return Err(bad_address()),
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if authority.is_empty() || authority.contains('@') {
            return Err(bad_address());
        }
        let (host, port) = split_authority(authority).ok_or_else(bad_address)?;
        let port = port.unwrap_or(if is_tls { 443 } else { 80 });
        if host.is_empty() || port == 0 {
            return Err(bad_address());
        }
        let is_loopback = host == "localhost"
            || host
                .parse::<IpAddr>()
                .is_ok_and(|address| address.is_loopback());
        if !is_tls && !is_loopback {
            return Err(bad_address());
        }
        Ok(Self { is_tls, host, port })
    }
}

pub(super) fn split_authority(authority: &str) -> Option<(String, Option<u16>)> {
    if let Some(bracketed) = authority.strip_prefix('[') {
        let (host, rest) = bracketed.split_once(']')?;
        return match rest.strip_prefix(':') {
            Some(port) => Some((host.to_string(), Some(port.parse().ok()?))),
            None if rest.is_empty() => Some((host.to_string(), None)),
            None => None,
        };
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => Some((host.to_string(), Some(port.parse().ok()?))),
        None => Some((authority.to_string(), None)),
    }
}

impl ProxiedHttp {
    pub async fn connect_stream(&self, url: &str) -> Result<BoxedStream, ConnectError> {
        self.connect_stream_with(url, &read_system_env()).await
    }

    async fn connect_stream_with(
        &self,
        url: &str,
        system: &SystemProxyEnv<SystemProxy>,
    ) -> Result<BoxedStream, ConnectError> {
        let route = self.route().map_err(ConnectError::Blocked)?;
        let target = Target::parse(url)?;
        let route = match route {
            Route::NoProxy => find_system_route(system, &target).unwrap_or(Route::NoProxy),
            via => via,
        };
        let tcp = match &route {
            Route::NoProxy => dial(&target.host, target.port).await?,
            Route::Via { uri, creds } => tunnel(uri, creds.as_ref(), &target).await?,
        };
        if !target.is_tls {
            return Ok(Box::new(tcp));
        }
        let connector = tokio_native_tls::native_tls::TlsConnector::new()
            .map_err(|e| ConnectError::Failed(e.to_string()))?;
        let tls = tokio_native_tls::TlsConnector::from(connector)
            .connect(&target.host, tcp)
            .await
            .map_err(|e| ConnectError::Failed(e.to_string()))?;
        Ok(Box::new(tls))
    }
}

use system::{find_system_route, read_system_env, SystemProxy};
use tunnel::{dial, tunnel};
pub(crate) mod system;
#[cfg(test)]
mod tests;
mod tunnel;
