use sone_audio::pipeline_probe::HwParamsState;
use sone_audio::signal_path::SignalPath;
use tidal_client::tidal_api::StreamInfo;

use super::format::{
    amplitude_to_slider_percent, display_format, format_rate, formats_equivalent,
    gain_factor_to_db, is_bit_depth_narrowed, non_empty, non_zero, signal_source_summary, EPSILON,
};

pub const DIRECT_ALSA: &str = "DirectAlsa";

pub struct Alterations {
    pub user_volume: f32,
    pub norm_factor: f32,
    pub is_user_volume_altered: bool,
    pub is_normalization_altered: bool,
    pub is_direct_alsa: bool,
    pub is_pristine: bool,
    pub is_format_lossy: bool,
    pub is_promotion_lossless: bool,
}

pub fn derive_alterations(path: Option<&SignalPath>) -> Alterations {
    let user_volume = path.map_or(1., |path| path.user_volume);
    let norm_factor = path.map_or(1., |path| path.norm_gain_factor);
    let is_user_volume_altered = (user_volume - 1.).abs() > EPSILON;
    let is_normalization_altered =
        path.is_some_and(|path| path.volume_normalization && (norm_factor - 1.).abs() > EPSILON);
    let is_direct_alsa = path.is_some_and(|path| path.backend.as_deref() == Some(DIRECT_ALSA));
    let upstream_format = path.and_then(|path| match is_direct_alsa {
        true => non_empty(&path.output_format),
        false => path
            .os_mixer
            .as_ref()
            .map(|mixer| mixer.sink_format.as_str())
            .or(non_empty(&path.output_format)),
    });
    let upstream_rate = path.and_then(|path| match is_direct_alsa {
        true => path.output_rate,
        false => path
            .os_mixer
            .as_ref()
            .and_then(|mixer| mixer.sink_rate)
            .or(path.output_rate),
    });
    let does_dac_match = path.is_none_or(|path| match &path.dac {
        None => true,
        Some(dac) if dac.state != HwParamsState::Active => true,
        Some(dac) => {
            formats_equivalent(Some(&dac.format), upstream_format)
                && Some(dac.rate) == upstream_rate
        }
    });
    let decoded = path.and_then(|path| non_empty(&path.decoded_format));
    let output = path.and_then(|path| non_empty(&path.output_format));
    let is_format_changed =
        decoded.is_some() && output.is_some() && !formats_equivalent(decoded, output);
    let is_format_lossy = is_format_changed && is_bit_depth_narrowed(decoded, output);
    let is_promotion_lossless = is_format_changed && !is_format_lossy;
    let is_pristine = path.is_some_and(|path| {
        is_direct_alsa
            && path.exclusive_mode
            && path.resampled_from.is_none()
            && path.format_fallback_from.is_none()
    }) && !is_user_volume_altered
        && !is_normalization_altered
        && !is_format_lossy
        && does_dac_match;
    Alterations {
        user_volume,
        norm_factor,
        is_user_volume_altered,
        is_normalization_altered,
        is_direct_alsa,
        is_pristine,
        is_format_lossy,
        is_promotion_lossless,
    }
}

pub fn signal_headline(path: Option<&SignalPath>, stream_info: Option<&StreamInfo>) -> String {
    let alterations = derive_alterations(path);
    let source = signal_source_summary(stream_info);
    let Some(path) = path.filter(|path| non_empty(&path.backend).is_some()) else {
        return "Idle \u{2014} no track playing".to_string();
    };
    if path.dac.is_none() && non_empty(&path.output_format).is_none() {
        return "Pipeline starting\u{2026}".to_string();
    }
    if path
        .dac
        .as_ref()
        .is_some_and(|dac| dac.state == HwParamsState::Closed)
    {
        return "DAC inactive \u{2014} output may be routed elsewhere".to_string();
    }
    if alterations.is_pristine {
        return match (alterations.is_promotion_lossless, source.is_empty()) {
            (true, _) => format!(
                "{} \u{2192} {} \u{2014} lossless promotion, every source bit preserved",
                display_format(path.decoded_format.as_deref()),
                display_format(path.output_format.as_deref())
            ),
            (false, false) => format!("{source} reaches your DAC untouched"),
            (false, true) => "Source PCM reaches your DAC untouched".to_string(),
        };
    }
    if let (Some(from), Some(to)) = (non_zero(path.resampled_from), non_zero(path.resampled_to)) {
        return format!(
            "Resampled {} \u{2192} {}",
            format_rate(Some(from)).unwrap_or_default(),
            format_rate(Some(to)).unwrap_or_default()
        );
    }
    if let (Some(from), Some(to)) = (
        non_empty(&path.format_fallback_from),
        non_empty(&path.format_fallback_to),
    ) {
        return format!("DAC refused {from} \u{2014} fell back to {to}");
    }
    if alterations.is_format_lossy {
        return format!(
            "Bit-depth reduced {} \u{2192} {}",
            display_format(path.decoded_format.as_deref()),
            display_format(path.output_format.as_deref())
        );
    }
    match (
        alterations.is_normalization_altered,
        alterations.is_user_volume_altered,
    ) {
        (true, true) => return "Samples scaled by volume slider and ReplayGain".to_string(),
        (true, false) => {
            return format!(
                "ReplayGain applied \u{b7} {}",
                gain_factor_to_db(alterations.norm_factor)
            )
        }
        (false, true) => {
            return format!(
                "Volume slider scaling samples \u{b7} {}%",
                amplitude_to_slider_percent(alterations.user_volume)
            )
        }
        (false, false) => {}
    }
    if let Some(mixer) = path
        .os_mixer
        .as_ref()
        .filter(|_| !alterations.is_direct_alsa)
    {
        return format!("Routed through {}", mixer.server);
    }
    if !path.bit_perfect {
        return "Bit-perfect mode off \u{2014} pipeline at unity, not guaranteed".to_string();
    }
    "Pipeline pass-through".to_string()
}
