use gpui_kit::App;
use serde::Deserialize;

use crate::toast::{ToastKind, Toaster};

const MAX_MESSAGE_CHARS: usize = 80;
const EARLY_END_CAUSE: &str = "ended_early";
const NETWORK_CAUSE: &str = "network";

#[derive(Deserialize)]
struct Resampled {
    from: u32,
    to: u32,
}

#[derive(Deserialize)]
struct BitDepthChanged {
    from: String,
    to: String,
}

#[derive(Deserialize)]
struct AudioError {
    kind: String,
    message: Option<String>,
    cause: Option<String>,
}

pub(super) fn is_early_end(payload: &str) -> bool {
    serde_json::from_str::<AudioError>(payload)
        .is_ok_and(|error| error.cause.as_deref() == Some(EARLY_END_CAUSE))
}

fn format_rate(rate: u32) -> String {
    match rate >= 1000 {
        true => format!("{}kHz", f64::from(rate) / 1000.),
        false => format!("{rate}Hz"),
    }
}

pub(super) fn describe_audio_error(payload: &str, is_proxy_enabled: bool) -> String {
    let Ok(error) = serde_json::from_str::<AudioError>(payload) else {
        return "Playback error".into();
    };
    if error.kind == super::failure::DEVICE_BUSY {
        return "Audio device is busy — close other apps using it".into();
    }
    if matches!(
        error.cause.as_deref(),
        Some(EARLY_END_CAUSE | NETWORK_CAUSE)
    ) {
        return match is_proxy_enabled {
            true => "Playback stopped — check your proxy settings".into(),
            false => "Playback stopped — the stream was interrupted".into(),
        };
    }
    match error.message.filter(|message| !message.is_empty()) {
        Some(message) if message.chars().count() > MAX_MESSAGE_CHARS => {
            let cut: String = message.chars().take(MAX_MESSAGE_CHARS).collect();
            format!("{cut}…")
        }
        Some(message) => message,
        None => "Playback error".into(),
    }
}

pub(super) fn show_audio_notice(name: &str, payload: &str, cx: &mut App) -> bool {
    let message = match name {
        "audio-resampled" => serde_json::from_str::<Resampled>(payload).map(|r| {
            let (from, to) = (format_rate(r.from), format_rate(r.to));
            format!("DAC doesn't support {from} — resampling to {to}")
        }),
        "audio-bit-depth-changed" => serde_json::from_str::<BitDepthChanged>(payload).map(|d| {
            format!(
                "DAC doesn't support {} — playing as {} (lossless)",
                d.from, d.to
            )
        }),
        _ => return false,
    };
    if let Ok(message) = message {
        Toaster::show(message, ToastKind::Info, cx);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{describe_audio_error, format_rate};

    #[test]
    fn rates_are_shown_like_the_web_toast() {
        assert_eq!(format_rate(44100), "44.1kHz");
        assert_eq!(format_rate(96000), "96kHz");
        assert_eq!(format_rate(800), "800Hz");
    }

    #[test]
    fn audio_errors_read_like_the_web_toast() {
        assert_eq!(
            describe_audio_error(r#"{"kind":"device_busy"}"#, true),
            "Audio device is busy — close other apps using it"
        );
        assert_eq!(describe_audio_error("{}", true), "Playback error");
        let long = format!(r#"{{"kind":"x","message":"{}"}}"#, "a".repeat(100));
        assert_eq!(describe_audio_error(&long, false).chars().count(), 81);
    }

    #[test]
    fn an_interrupted_stream_is_named_without_the_pipeline_text() {
        for cause in ["network", "ended_early"] {
            let payload = format!(
                r#"{{"kind":"playback_error","message":"Not Found (404)","cause":"{cause}"}}"#
            );
            assert_eq!(
                [false, true]
                    .map(|is_proxy_enabled| describe_audio_error(&payload, is_proxy_enabled)),
                [
                    "Playback stopped — the stream was interrupted",
                    "Playback stopped — check your proxy settings",
                ]
            );
        }
        let decode_error = r#"{"kind":"playback_error","message":"Bad data","cause":"other"}"#;
        assert_eq!(describe_audio_error(decode_error, true), "Bad data");
    }
}
