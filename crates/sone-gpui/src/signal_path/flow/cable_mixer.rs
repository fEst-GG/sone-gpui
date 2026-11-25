use sone_audio::signal_path::SignalPath;

use super::{short_rate, state_of, Alteration, CableSpec};
use crate::signal_path::format::{
    conversion_state, display_format, format_rate_or_dash, formats_equivalent, non_empty, non_zero,
    ConversionState,
};
use crate::signal_path::verdict::Alterations;

pub(super) fn build(path: Option<&SignalPath>, alterations: &Alterations) -> CableSpec {
    let mut found: Vec<Alteration> = Vec::new();
    let resample =
        path.and_then(|path| non_zero(path.resampled_from).zip(non_zero(path.resampled_to)));
    if let Some((from, to)) = resample {
        found.push(Alteration {
            is_lossy: true,
            label: "RESAMPLED",
            detail: format!(
                "{} \u{2192} {}",
                format_rate_or_dash(Some(from)),
                format_rate_or_dash(Some(to))
            ),
            reason: "DAC does not accept the source rate at the chosen exclusive mode".to_string(),
            headline: None,
            short: None,
        });
    }
    let promotion = path.and_then(|path| {
        let from = non_empty(&path.promoted_from)?;
        let to = non_empty(&path.promoted_to)?;
        (path.promoted_to == path.output_format).then_some((from, to))
    });
    if let Some((from, to)) = promotion {
        found.push(Alteration {
            is_lossy: false,
            label: "PROMOTED",
            detail: format!(
                "{} \u{2192} {}",
                display_format(Some(from)),
                display_format(Some(to))
            ),
            reason: "Lossless zero-pad \u{2014} sample values preserved".to_string(),
            headline: None,
            short: None,
        });
    }
    let is_repacked = alterations.is_direct_alsa
        && path.is_some_and(|path| {
            let (decoded, output) = (
                non_empty(&path.decoded_format),
                non_empty(&path.output_format),
            );
            decoded.is_some() && output.is_some() && !formats_equivalent(decoded, output)
        });
    if let (true, Some(path)) = (is_repacked, path) {
        found.push(Alteration {
            is_lossy: false,
            label: "CONTAINER REPACK",
            detail: format!(
                "{} \u{2192} {}",
                display_format(path.decoded_format.as_deref()),
                display_format(path.output_format.as_deref())
            ),
            reason: "audioconvert repacked the sample container \u{2014} audio bits preserved, byte layout differs".to_string(),
            headline: None,
            short: None,
        });
    }
    let mixer_rate = path
        .and_then(|path| path.os_mixer.as_ref())
        .and_then(|mixer| mixer.sink_rate);
    let diverging = path
        .filter(|_| !alterations.is_direct_alsa)
        .and_then(|path| {
            let mixer = path
                .os_mixer
                .as_ref()
                .filter(|mixer| !mixer.sink_format.is_empty())?;
            let decoded = non_empty(&path.decoded_format)?;
            let is_rate_changed = matches!(
                (path.decoded_rate, mixer_rate),
                (Some(decoded_rate), Some(mixer_rate)) if mixer_rate != decoded_rate
            );
            let is_diverging =
                !formats_equivalent(Some(decoded), Some(&mixer.sink_format)) || is_rate_changed;
            is_diverging.then_some((path, mixer, decoded, is_rate_changed))
        });
    if let Some((path, mixer, decoded, is_rate_changed)) = diverging {
        let state = conversion_state(
            Some(decoded),
            Some(&mixer.sink_format),
            path.decoded_rate,
            mixer_rate,
            None,
        );
        let server = mixer.server.as_str();
        let mixer_spec = match mixer_rate {
            Some(rate) => format!(
                "{}/{}",
                display_format(Some(&mixer.sink_format)),
                format_rate_or_dash(Some(rate))
            ),
            None => display_format(Some(&mixer.sink_format)),
        };
        found.push(Alteration {
            is_lossy: state == ConversionState::Lossy,
            label: "MIX CONVERSION",
            detail: format!(
                "pipeline {}/{} \u{2192} mixer {mixer_spec}",
                display_format(Some(decoded)),
                format_rate_or_dash(path.decoded_rate)
            ),
            reason: match (state, is_rate_changed) {
                (ConversionState::Altered, _) => format!("{server} widened/repacked the stream into its internal mix format \u{2014} audio bits preserved"),
                (ConversionState::Lossy, true) => format!("{server} resampled the stream to its internal mix rate"),
                (ConversionState::Lossy, false) => format!("{server} reduced bit depth converting into its internal mix format"),
            },
            short: Some(short_conversion(
                Some(decoded),
                path.decoded_rate,
                Some(&mixer.sink_format),
                mixer_rate,
            )),
            headline: Some(match is_rate_changed {
                true => format!(
                    "Resampled {} \u{2192} {} by {server}",
                    format_rate_or_dash(path.decoded_rate),
                    format_rate_or_dash(mixer_rate)
                ),
                false => format!(
                    "Bit depth reduced {} \u{2192} {} by {server}",
                    display_format(Some(decoded)),
                    display_format(Some(&mixer.sink_format))
                ),
            }),
        });
    }
    let caption = match (resample, promotion, diverging.is_some(), is_repacked) {
        (Some((from, to)), ..) => format!(
            "resample {}\u{2192}{}",
            short_rate(Some(from)),
            short_rate(Some(to))
        ),
        (None, Some((from, to)), ..) => format!(
            "promote {}\u{2192}{}",
            display_format(Some(from)),
            display_format(Some(to))
        ),
        (None, None, true, _) => "mix conversion".to_string(),
        (None, None, false, true) => "container repack".to_string(),
        _ => "pass-thru".to_string(),
    };
    CableSpec {
        state: state_of(&found),
        caption,
        alterations: found,
    }
}

pub(super) fn short_conversion(
    from_format: Option<&str>,
    from_rate: Option<u32>,
    to_format: Option<&str>,
    to_rate: Option<u32>,
) -> String {
    let side = |format: Option<&str>, rate: Option<u32>| match non_zero(rate) {
        Some(rate) => format!(
            "{}/{}",
            display_format(format),
            format_rate_or_dash(Some(rate))
        ),
        None => display_format(format),
    };
    format!(
        "{} \u{2192} {}",
        side(from_format, from_rate),
        side(to_format, to_rate)
    )
}
