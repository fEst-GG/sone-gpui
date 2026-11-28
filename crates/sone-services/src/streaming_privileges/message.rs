use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::json;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Incoming {
    Reconnect,
    Takeover {
        session_id: Option<String>,
        device: Option<String>,
        started_at_ms: Option<u64>,
    },
    Unrecognized,
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    payload: Payload,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Payload {
    session_id: Option<String>,
    client_display_name: Option<String>,
    started_at: Option<serde_json::Value>,
}

pub(super) fn parse(text: &str) -> Incoming {
    let Ok(envelope) = serde_json::from_str::<Envelope>(text) else {
        return Incoming::Unrecognized;
    };
    match envelope.kind.as_str() {
        "RECONNECT" => Incoming::Reconnect,
        "PRIVILEGED_SESSION_NOTIFICATION" | "STREAMING_PRIVILEGES_REVOKED" => Incoming::Takeover {
            session_id: envelope.payload.session_id,
            device: envelope
                .payload
                .client_display_name
                .filter(|name| !name.is_empty()),
            started_at_ms: envelope.payload.started_at.and_then(|value| value.as_u64()),
        },
        _ => Incoming::Unrecognized,
    }
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

pub(super) fn build_user_action(display_name: &str, started_at: u64) -> String {
    json!({
        "type": "USER_ACTION",
        "payload": { "startedAt": started_at, "clientDisplayName": display_name },
    })
    .to_string()
}
