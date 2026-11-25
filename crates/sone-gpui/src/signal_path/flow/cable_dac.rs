use sone_audio::pipeline_probe::HwParamsState;
use sone_audio::signal_path::SignalPath;

use super::cable_mixer::short_conversion;
use super::{short_rate, state_of, Alteration, CableSpec};
use crate::signal_path::format::{
    amplitude_to_slider_percent, conversion_state, display_format, format_rate_or_dash,
    formats_equivalent, gain_factor_to_db, non_empty, ConversionState,
};
use crate::signal_path::verdict::Alterations;

const OS_VOLUME_EPSILON: f32 = 1e-3;

fn alteration(is_lossy: bool, label: &'static str, detail: String, reason: String) -> Alteration {
    Alteration {
        is_lossy,
        label,
        detail,
        reason,
        headline: None,
        short: None,
    }
}

pub(super) fn build(path: Option<&SignalPath>, alterations: &Alterations) -> CableSpec {
    let mut found: Vec<Alteration> = Vec::new();
    let is_direct = alterations.is_direct_alsa;
    let fallback = path.and_then(|path| {
        non_empty(&path.format_fallback_from).zip(non_empty(&path.format_fallback_to))
    });
    if let Some((from, to)) = fallback {
        found.push(alteration(
            true,
            "FORMAT FALLBACK",
            format!(
                "{} \u{2192} {}",
                display_format(Some(from)),
                display_format(Some(to))
            ),
            "DAC rejected requested format \u{2014} fell back to nearest accepted".to_string(),
        ));
    }
    if alterations.is_user_volume_altered {
        found.push(alteration(
            false,
            "VOLUME",
            format!(
                "{}% ({})",
                amplitude_to_slider_percent(alterations.user_volume),
                gain_factor_to_db(alterations.user_volume)
            ),
            "Software volume scales samples in the writer thread".to_string(),
        ));
    }
    if alterations.is_normalization_altered {
        found.push(Alteration {
            short: Some(gain_factor_to_db(alterations.norm_factor)),
            ..alteration(
                false,
                "REPLAYGAIN",
                format!(
                    "{} (\u{d7}{:.3})",
                    gain_factor_to_db(alterations.norm_factor),
                    alterations.norm_factor
                ),
                "Loudness normalization scales samples before output".to_string(),
            )
        });
    }
    let mixer = path.and_then(|path| path.os_mixer.as_ref());
    let server = mixer.map_or("OS mixer", |mixer| mixer.server.as_str());
    let is_muted = !is_direct && mixer.is_some_and(|mixer| mixer.sink_muted);
    let is_volume_altered = !is_direct
        && mixer.is_some_and(|mixer| {
            !mixer.sink_muted && (mixer.sink_volume - 1.).abs() > OS_VOLUME_EPSILON
        });
    if is_muted {
        found.push(Alteration {
            headline: Some(format!(
                "{} has the output muted",
                mixer.map_or("The OS mixer", |mixer| mixer.server.as_str())
            )),
            ..alteration(
                true,
                "OS MUTED",
                format!("{server} sink is muted"),
                "OS mixer is muted \u{2014} samples are zeroed before reaching the DAC".to_string(),
            )
        });
    } else if let (true, Some(mixer)) = (is_volume_altered, mixer) {
        found.push(alteration(
            false,
            "OS VOLUME",
            format!(
                "{}% ({})",
                mixer.sink_volume_percent,
                gain_factor_to_db(mixer.sink_volume)
            ),
            format!("{server} scales samples by this factor before the kernel write"),
        ));
    }
    let route: &[_] = match (is_direct, mixer) {
        (false, Some(mixer)) => &mixer.virtual_route,
        _ => &[],
    };
    if !route.is_empty() {
        found.push(Alteration {
            short: Some(match route {
                [only] => only.name.clone(),
                _ => format!("{} virtual sinks", route.len()),
            }),
            ..alteration(
                false,
                "VIRTUAL ROUTING",
                route
                    .iter()
                    .map(|hop| match hop.rate.filter(|rate| *rate != 0) {
                        Some(rate) => format!("{} ({})", hop.name, short_rate(Some(rate))),
                        None => hop.name.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join(" \u{2192} "),
                "Audio passes through virtual sinks before the DAC \u{2014} any processing they apply is invisible to SONE".to_string(),
            )
        });
    }
    let known_hops: Vec<_> = route.iter().filter(|hop| hop.rate.is_some()).collect();
    let mut route_resamples = 0;
    for pair in known_hops.windows(2) {
        let (previous, hop) = (pair[0], pair[1]);
        if previous.rate != hop.rate {
            route_resamples += 1;
            found.push(Alteration {
                short: Some(format!(
                    "{} \u{2192} {}",
                    format_rate_or_dash(previous.rate),
                    format_rate_or_dash(hop.rate)
                )),
                ..alteration(
                    true,
                    "ROUTE RESAMPLE",
                    format!(
                        "{} {} \u{2192} {} {}",
                        previous.name,
                        short_rate(previous.rate),
                        hop.name,
                        short_rate(hop.rate)
                    ),
                    "Virtual sinks run at different rates \u{2014} audio is resampled between them"
                        .to_string(),
                )
            });
        }
    }
    let upstream_format = path.and_then(|path| match is_direct {
        true => non_empty(&path.output_format),
        false => mixer
            .map(|mixer| mixer.sink_format.as_str())
            .or(non_empty(&path.output_format)),
    });
    let route_out_rate = match route.last() {
        Some(hop) => hop.rate,
        None => mixer.and_then(|mixer| mixer.sink_rate),
    };
    let upstream_rate = path.and_then(|path| match (is_direct, mixer) {
        (true, _) | (false, None) => path.output_rate,
        (false, Some(_)) => route_out_rate,
    });
    let dac = path.and_then(|path| path.dac.as_ref());
    let is_dac_diverging = dac.is_some_and(|dac| {
        dac.state == HwParamsState::Active
            && upstream_format.is_some_and(|format| !format.is_empty())
            && upstream_rate.is_some_and(|rate| {
                !formats_equivalent(Some(&dac.format), upstream_format) || dac.rate != rate
            })
    });
    let mixer_rate = mixer.and_then(|mixer| mixer.sink_rate);
    let are_samples_untouched = !is_direct
        && route.is_empty()
        && !is_muted
        && !is_volume_altered
        && matches!(
            (path.and_then(|path| path.decoded_rate), mixer_rate),
            (Some(decoded), Some(mixer)) if decoded == mixer
        );
    if let (true, Some(dac)) = (is_dac_diverging, dac) {
        let state = conversion_state(
            upstream_format,
            Some(&dac.format),
            upstream_rate,
            Some(dac.rate),
            are_samples_untouched
                .then(|| path.and_then(|path| non_empty(&path.decoded_format)))
                .flatten(),
        );
        let is_rate_changed = Some(dac.rate) != upstream_rate;
        found.push(Alteration {
            short: Some(short_conversion(
                upstream_format,
                upstream_rate,
                Some(&dac.format),
                Some(dac.rate),
            )),
            ..alteration(
                state == ConversionState::Lossy,
                "OS-LAYER CONVERSION",
                format!(
                    "{} {}/{} \u{2192} DAC {}/{}",
                    if is_direct { "pipeline" } else { "mixer" },
                    display_format(upstream_format),
                    format_rate_or_dash(upstream_rate),
                    display_format(Some(&dac.format)),
                    format_rate_or_dash(Some(dac.rate))
                ),
                match (state, is_rate_changed) {
                    (ConversionState::Altered, _) => format!("{server} widened/repacked the stream before it reached ALSA \u{2014} audio bits preserved"),
                    (ConversionState::Lossy, true) => format!("{server} resampled the stream before it reached ALSA"),
                    (ConversionState::Lossy, false) => format!("{server} reduced bit depth before it reached ALSA"),
                },
            )
        });
    }
    let device_rate = mixer.and_then(|mixer| mixer.device_rate);
    let is_device_resampled = !is_direct
        && dac.is_none_or(|dac| dac.state != HwParamsState::Active)
        && matches!((upstream_rate, device_rate), (Some(upstream), Some(device)) if upstream != device);
    if is_device_resampled {
        found.push(Alteration {
            short: Some(format!(
                "{} \u{2192} {}",
                format_rate_or_dash(upstream_rate),
                format_rate_or_dash(device_rate)
            )),
            ..alteration(
                true,
                "OS-LAYER CONVERSION",
                format!(
                    "mixer {} \u{2192} device {}",
                    format_rate_or_dash(upstream_rate),
                    format_rate_or_dash(device_rate)
                ),
                format!("{server} resampled the stream before it reached the device"),
            )
        });
    }
    let caption = if let Some((from, to)) = fallback {
        format!(
            "fallback {}\u{2192}{}",
            display_format(Some(from)),
            display_format(Some(to))
        )
    } else if is_muted {
        "OS muted".to_string()
    } else if is_dac_diverging || is_device_resampled {
        "OS-layer conversion".to_string()
    } else if route_resamples > 0 {
        "route resample".to_string()
    } else if !route.is_empty() {
        "virtual routing".to_string()
    } else if let (true, Some(mixer)) = (is_volume_altered, mixer) {
        format!("OS vol {}", gain_factor_to_db(mixer.sink_volume))
    } else if alterations.is_user_volume_altered || alterations.is_normalization_altered {
        "gain applied".to_string()
    } else {
        "pass-thru".to_string()
    };
    CableSpec {
        state: state_of(&found),
        caption,
        alterations: found,
    }
}
