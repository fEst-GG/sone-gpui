use std::net::IpAddr;

use sone_core::percent;

use super::Target;
use crate::env_uri::parse_env_proxy;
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
    let proxy = parse_env_proxy(value)?;
    let is_dialable = matches!(
        proxy.scheme.as_str(),
        "http" | "https" | "socks5" | "socks5h"
    );
    if !is_dialable || !is_plain_host(&proxy.host) {
        return Some(SystemProxy::unsupported());
    }
    let creds = proxy.login.as_deref().map(|login| {
        let (user, pass) = login.split_once(':').unwrap_or((login, ""));
        Creds {
            user: percent::decode(user),
            pass: percent::decode(pass),
        }
    });
    Some(SystemProxy {
        scheme: proxy.scheme,
        host: proxy.host,
        port: proxy.port,
        creds,
    })
}

fn is_plain_host(host: &str) -> bool {
    if host.starts_with('[') {
        return true;
    }
    !host.is_empty()
        && !host.contains(|c: char| {
            !c.is_ascii()
                || c.is_ascii_whitespace()
                || c.is_ascii_control()
                || "%:[]<>^|".contains(c)
        })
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
    let entry = entry.to_ascii_lowercase();
    let entry = entry.as_str();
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
