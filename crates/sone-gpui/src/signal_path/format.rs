use sone_audio::signal_path::SignalPath;
use tidal_client::tidal_api::StreamInfo;

pub const EPSILON: f32 = 1e-3;

const ALSA_TO_GSTREAMER: [(&str, &str); 10] = [
    ("S16_LE", "S16LE"),
    ("S24_LE", "S24_32LE"),
    ("S24_3LE", "S24LE"),
    ("S32_LE", "S32LE"),
    ("FLOAT_LE", "F32LE"),
    ("S16_BE", "S16BE"),
    ("S24_BE", "S24_32BE"),
    ("S24_3BE", "S24BE"),
    ("S32_BE", "S32BE"),
    ("FLOAT_BE", "F32BE"),
];

pub fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.is_empty())
}

pub fn non_zero(value: Option<u32>) -> Option<u32> {
    value.filter(|value| *value != 0)
}

fn to_gstreamer_format(format: &str) -> String {
    let upper = format.to_uppercase().replace('-', "_");
    if let Some((_, gstreamer)) = ALSA_TO_GSTREAMER.iter().find(|(alsa, _)| *alsa == upper) {
        return (*gstreamer).to_string();
    }
    match upper.as_str() {
        "FLOAT" | "FLOAT32" | "FLOAT32LE" => "F32LE".to_string(),
        "FLOAT64" | "FLOAT64LE" => "F64LE".to_string(),
        _ => upper,
    }
}

pub fn display_format(format: Option<&str>) -> String {
    match format.filter(|format| !format.is_empty()) {
        Some(format) => to_gstreamer_format(format),
        None => "\u{2014}".to_string(),
    }
}

pub fn formats_equivalent(first: Option<&str>, second: Option<&str>) -> bool {
    match (
        first.filter(|format| !format.is_empty()),
        second.filter(|format| !format.is_empty()),
    ) {
        (Some(first), Some(second)) => to_gstreamer_format(first) == to_gstreamer_format(second),
        _ => false,
    }
}

pub fn format_rate(hz: Option<u32>) -> Option<String> {
    let hz = non_zero(hz)?;
    Some(match hz >= 1000 {
        true if hz.is_multiple_of(1000) => format!("{} kHz", hz / 1000),
        true => format!("{:.1} kHz", hz as f32 / 1000.),
        false => format!("{hz} Hz"),
    })
}

pub fn format_rate_or_dash(hz: Option<u32>) -> String {
    format_rate(hz).unwrap_or_else(|| "\u{2014}".to_string())
}

pub fn gain_factor_to_db(factor: f32) -> String {
    if (factor - 1.).abs() < EPSILON {
        return "0.0 dB".to_string();
    }
    if factor <= 0. {
        return "\u{2212}\u{221e} dB".to_string();
    }
    let db = 20. * factor.log10();
    let sign = if db >= 0. { "+" } else { "" };
    format!("{sign}{db:.1} dB")
}

pub fn amplitude_to_slider_percent(amplitude: f32) -> u32 {
    if amplitude <= 0. {
        return 0;
    }
    (amplitude.cbrt() * 100.).round() as u32
}

fn audio_bit_depth(format: Option<&str>) -> u32 {
    let Some(format) = format.filter(|format| !format.is_empty()) else {
        return 0;
    };
    match to_gstreamer_format(format).as_str() {
        "S16LE" | "S16BE" => 16,
        "S24LE" | "S24BE" | "S24_32LE" | "S24_32BE" => 24,
        "S32LE" | "S32BE" => 32,
        "F32LE" | "F32BE" => 24,
        _ => 0,
    }
}

pub fn is_bit_depth_narrowed(from: Option<&str>, to: Option<&str>) -> bool {
    audio_bit_depth(to) < audio_bit_depth(from)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversionState {
    Altered,
    Lossy,
}

pub fn conversion_state(
    from_format: Option<&str>,
    to_format: Option<&str>,
    from_rate: Option<u32>,
    to_rate: Option<u32>,
    source_format: Option<&str>,
) -> ConversionState {
    let is_rate_changed = matches!((from_rate, to_rate), (Some(from), Some(to)) if from != to);
    let source_bits = audio_bit_depth(source_format);
    let from_bits = match source_bits {
        0 => audio_bit_depth(from_format),
        bits => audio_bit_depth(from_format).min(bits),
    };
    let is_narrowed = audio_bit_depth(to_format) < from_bits;
    match is_rate_changed || is_narrowed {
        true => ConversionState::Lossy,
        false => ConversionState::Altered,
    }
}

pub fn dac_display_name(path: Option<&SignalPath>) -> Option<String> {
    let card_name = path
        .and_then(|path| path.dac.as_ref())
        .map(|dac| dac.card_name.as_str())
        .filter(|name| !name.is_empty());
    if let Some(card_name) = card_name {
        let mut name = card_name;
        if let Some(index) = name.find(" - ").filter(|index| *index > 0) {
            name = &name[index + 3..];
        }
        if let Some(index) = name.find(" at ").filter(|index| *index > 0) {
            name = &name[..index];
        }
        if !name.trim().is_empty() {
            return Some(name.trim().to_string());
        }
    }
    path.and_then(|path| path.output_device.clone())
}

pub fn format_source_rate(sample_rate: u32) -> String {
    match sample_rate.is_multiple_of(1000) {
        true => format!("{}", sample_rate / 1000),
        false => format!("{:.1}", sample_rate as f32 / 1000.),
    }
}

pub fn signal_source_summary(stream_info: Option<&StreamInfo>) -> String {
    let bit_depth = stream_info
        .and_then(|info| info.bit_depth)
        .filter(|bits| *bits > 0);
    let sample_rate = stream_info
        .and_then(|info| info.sample_rate)
        .filter(|rate| *rate > 0);
    let codec = stream_info
        .and_then(|info| info.codec.as_deref())
        .filter(|codec| !codec.is_empty())
        .map(str::to_uppercase);
    let depth_and_rate = match (bit_depth, sample_rate) {
        (Some(bits), Some(rate)) => Some(format!("{bits}/{}", format_source_rate(rate))),
        _ => None,
    };
    [codec, depth_and_rate]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::{
        amplitude_to_slider_percent, conversion_state, display_format, format_rate,
        formats_equivalent, gain_factor_to_db, ConversionState,
    };

    #[test]
    fn formats_are_shown_in_gstreamer_naming_whatever_their_source() {
        assert_eq!(display_format(Some("S24_LE")), "S24_32LE");
        assert_eq!(display_format(Some("s24-3le")), "S24LE");
        assert_eq!(display_format(Some("float32le")), "F32LE");
        assert_eq!(display_format(None), "\u{2014}");
        assert!(formats_equivalent(Some("S32_LE"), Some("s32le")));
        assert!(!formats_equivalent(Some("S24_32LE"), Some("S24LE")));
    }

    #[test]
    fn rates_and_gains_are_written_for_people() {
        assert_eq!(format_rate(Some(44100)).as_deref(), Some("44.1 kHz"));
        assert_eq!(format_rate(Some(96000)).as_deref(), Some("96 kHz"));
        assert_eq!(format_rate(Some(800)).as_deref(), Some("800 Hz"));
        assert_eq!(format_rate(None), None);
        assert_eq!(gain_factor_to_db(1.), "0.0 dB");
        assert_eq!(gain_factor_to_db(0.5), "-6.0 dB");
        assert_eq!(gain_factor_to_db(2.), "+6.0 dB");
        assert_eq!(gain_factor_to_db(0.), "\u{2212}\u{221e} dB");
        assert_eq!(amplitude_to_slider_percent(0.125), 50);
    }

    #[test]
    fn a_narrower_destination_or_a_new_rate_is_lossy_and_widening_is_not() {
        let state = |from, to, rates: (u32, u32), source| {
            conversion_state(Some(from), Some(to), Some(rates.0), Some(rates.1), source)
        };
        assert_eq!(
            state("S24_32LE", "S32LE", (48000, 48000), None),
            ConversionState::Altered
        );
        assert_eq!(
            state("S32LE", "S16LE", (48000, 48000), None),
            ConversionState::Lossy
        );
        assert_eq!(
            state("S24_32LE", "S24_32LE", (48000, 44100), None),
            ConversionState::Lossy
        );
        assert_eq!(
            state("F32LE", "S16LE", (48000, 48000), Some("S16LE")),
            ConversionState::Altered
        );
    }
}
