use gpui_kit::App;
use serde::Deserialize;

use crate::toast::{ToastKind, Toaster};

const MAX_MESSAGE_CHARS: usize = 80;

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
}

fn format_rate(rate: u32) -> String {
    match rate >= 1000 {
        true => format!("{}kHz", f64::from(rate) / 1000.),
        false => format!("{rate}Hz"),
    }
}

pub(super) fn describe_audio_error(payload: &str) -> String {
    let Ok(error) = serde_json::from_str::<AudioError>(payload) else {
        return "Playback error".into();
    };
    if error.kind == super::failure::DEVICE_BUSY {
        return "Audio device is busy — close other apps using it".into();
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
            describe_audio_error(r#"{"kind":"device_busy"}"#),
            "Audio device is busy — close other apps using it"
        );
        assert_eq!(describe_audio_error("{}"), "Playback error");
        let long = format!(r#"{{"kind":"x","message":"{}"}}"#, "a".repeat(100));
        assert_eq!(describe_audio_error(&long).chars().count(), 81);
    }
}
