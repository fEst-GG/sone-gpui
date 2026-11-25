use gpui_kit::{rgb, Rgba};
use sone_net::proxy::ProxyStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Blocked,
    Unreachable,
}

impl Tone {
    pub(super) fn accent(self) -> Rgba {
        match self {
            Tone::Blocked => rgb(0xff6666),
            Tone::Unreachable => rgb(0xe8a33d),
        }
    }

    pub(super) fn dismiss_hint(self) -> &'static str {
        match self {
            Tone::Blocked => "Dismiss — shown again if the reason changes",
            Tone::Unreachable => "Dismiss — shown again the next time this happens",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Notice {
    pub(super) tone: Tone,
    pub(super) headline: String,
    pub(super) detail: String,
    pub(super) key: String,
}

pub(super) fn describe(status: &ProxyStatus) -> Option<Notice> {
    match status {
        ProxyStatus::Blocked { reason } => {
            let reason = reason.trim();
            Some(Notice {
                tone: Tone::Blocked,
                headline: "Proxy blocked — nothing can connect.".into(),
                detail: match reason.is_empty() {
                    true => "The proxy settings are unusable".into(),
                    false => reason.into(),
                },
                key: format!("blocked:{reason}"),
            })
        }
        ProxyStatus::Unreachable { endpoint } => {
            let endpoint = endpoint.trim();
            Some(Notice {
                tone: Tone::Unreachable,
                headline: match endpoint.is_empty() {
                    true => "SONE isn't getting a reply through the proxy.".into(),
                    false => format!("SONE isn't getting a reply through the proxy at {endpoint}."),
                },
                detail: "Requests are going out and nothing is coming back. The proxy may be unreachable, it may be refusing the connection — a rejected password or a blocked destination look the same from here — or this machine may be offline.".into(),
                key: format!("unreachable:{endpoint}"),
            })
        }
        ProxyStatus::Off | ProxyStatus::Active { .. } => None,
    }
}
