use std::net::IpAddr;

use super::Target;
use crate::proxy::{
    scrubbed_env, system_proxy_from_env, Creds, Route, SystemProxyEnv, PROXY_ENV_VARS,
};

const UNSUPPORTED_SCHEME: &str = "unsupported";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SystemProxy {
    scheme: String,
    host: String,
    port: u16,
    creds: Option<Creds>,
}

impl SystemProxy {
    fn unsupported() -> Self {
        Self {
            scheme: UNSUPPORTED_SCHEME.into(),
            host: String::new(),
            port: 0,
            creds: None,
        }
    }
}

pub(super) fn read_system_env() -> SystemProxyEnv<SystemProxy> {
    resolve_system_env(scrubbed_env(), |name| std::env::var(name).ok())
}

pub(super) fn resolve_system_env(
    captured: &[(String, String)],
    read_variable: impl Fn(&str) -> Option<String>,
) -> SystemProxyEnv<SystemProxy> {
    let live_vars: Vec<(String, String)>;
    let vars = if captured.is_empty() {
        live_vars = PROXY_ENV_VARS
            .iter()
            .filter_map(|name| read_variable(name).map(|value| (name.to_string(), value)))
            .collect();
        &live_vars
    } else {
        captured
    };
    system_proxy_from_env(vars, |_, value| parse_proxy(value))
}

pub(crate) fn parse_proxy(value: &str) -> Option<SystemProxy> {
    let value = value.trim();
    let (scheme, rest) = match value.split_once("://") {
        Some((scheme, rest)) if is_scheme(scheme) => (scheme.to_ascii_lowercase(), rest),
        Some(_) => return Some(SystemProxy::unsupported()),
        None => ("http".to_string(), value),
    };
    let default_port = match scheme.as_str() {
        "http" => 80,
        "https" => 443,
        "socks5" | "socks5h" => 1080,
        _ => return None,
    };
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    let (login, location) = match authority.rsplit_once('@') {
        Some((login, location)) => (Some(login), location),
        None => (None, authority),
    };
    let (host, port) = split_location(location)?;
    let Some(host) = host else {
        return Some(SystemProxy::unsupported());
    };
    if host.is_empty() {
        return None;
    }
    let port = match port {
        Some("") | None => default_port,
        Some(port) if port.bytes().all(|b| b.is_ascii_digit()) => port.parse().ok()?,
        Some(_) => return None,
    };
    let creds = login.and_then(|login| {
        let (user, pass) = login.split_once(':')?;
        (!pass.is_empty()).then(|| Creds {
            user: decode_percent(user),
            pass: decode_percent(pass),
        })
    });
    Some(SystemProxy {
        scheme,
        host: host.to_string(),
        port,
        creds,
    })
}

fn is_scheme(scheme: &str) -> bool {
    let mut characters = scheme.chars();
    characters.next().is_some_and(|c| c.is_ascii_alphabetic())
        && characters.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn split_location(location: &str) -> Option<(Option<&str>, Option<&str>)> {
    if location.starts_with('[') {
        let end = location.find(']')?;
        let host = &location[..=end];
        return match location[end + 1..].strip_prefix(':') {
            Some(port) => Some((Some(host), Some(port))),
            None if location.len() == end + 1 => Some((Some(host), None)),
            None => None,
        };
    }
    let is_plain = |host: &str| {
        !host.contains(|c: char| {
            !c.is_ascii()
                || c.is_ascii_whitespace()
                || c.is_ascii_control()
                || "%:[]<>^|".contains(c)
        })
    };
    match location.split_once(':') {
        Some((host, port)) if is_plain(host) && !port.contains(':') => {
            Some((Some(host), Some(port)))
        }
        None if is_plain(location) => Some((Some(location), None)),
        _ => Some((None, None)),
    }
}

fn decode_percent(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let pair = bytes
            .get(index + 1..index + 3)
            .filter(|pair| pair.iter().all(u8::is_ascii_hexdigit))
            .and_then(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok());
        match (bytes[index], pair) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                index += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

pub(super) fn find_system_route(
    system: &SystemProxyEnv<SystemProxy>,
    target: &Target,
) -> Option<Route> {
    let proxy = match target.is_tls {
        true => system.https.as_ref(),
        false => system.http.as_ref(),
    }?;
    if is_bypassed(system.no_proxy.as_deref(), &target.host) {
        return None;
    }
    Some(Route::Via {
        uri: format!("{}://{}:{}", proxy.scheme, proxy.host, proxy.port),
        creds: proxy.creds.clone(),
    })
}

fn is_bypassed(no_proxy: Option<&str>, host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    let address = host.parse::<IpAddr>().ok();
    no_proxy
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .any(|entry| match (address, parse_address_entry(entry)) {
            (Some(address), Some((network, prefix))) => contains(network, prefix, address),
            (None, None) => matches_domain(entry, &host),
            _ => false,
        })
}

fn parse_address_entry(entry: &str) -> Option<(IpAddr, u8)> {
    let (address, prefix) = match entry.split_once('/') {
        Some((address, prefix)) => (address.parse::<IpAddr>().ok()?, Some(prefix.parse().ok()?)),
        None => (entry.parse::<IpAddr>().ok()?, None),
    };
    let width = if address.is_ipv4() { 32 } else { 128 };
    match prefix {
        Some(prefix) if prefix > width => None,
        prefix => Some((address, prefix.unwrap_or(width))),
    }
}

fn contains(network: IpAddr, prefix: u8, address: IpAddr) -> bool {
    match (network, address) {
        (IpAddr::V4(network), IpAddr::V4(address)) => {
            let mask = u32::MAX.checked_shl(32 - u32::from(prefix)).unwrap_or(0);
            u32::from(network) & mask == u32::from(address) & mask
        }
        (IpAddr::V6(network), IpAddr::V6(address)) => {
            let mask = u128::MAX.checked_shl(128 - u32::from(prefix)).unwrap_or(0);
            u128::from(network) & mask == u128::from(address) & mask
        }
        _ => false,
    }
}

fn matches_domain(entry: &str, host: &str) -> bool {
    if entry.is_empty() {
        return false;
    }
    if entry == "*" || entry == host || entry.strip_prefix('.') == Some(host) {
        return true;
    }
    match host.strip_suffix(entry) {
        Some(before) => entry.starts_with('.') || before.ends_with('.'),
        None => false,
    }
}
