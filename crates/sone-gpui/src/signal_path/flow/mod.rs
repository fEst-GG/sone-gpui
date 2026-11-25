mod cable_dac;
mod cable_mixer;

use sone_audio::signal_path::SignalPath;
use tidal_client::tidal_api::{StreamInfo, TidalTrack};

use super::format::{display_format, format_rate, non_empty, non_zero};
use super::verdict::{derive_alterations, signal_headline};
use crate::library::format_artist_names;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CableState {
    Pristine,
    Altered,
    Lossy,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alteration {
    pub is_lossy: bool,
    pub label: &'static str,
    pub detail: String,
    pub reason: String,
    pub headline: Option<String>,
    pub short: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NodeSpec {
    pub title: &'static str,
    pub primary: String,
    pub secondary: Option<String>,
    pub tertiary: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CableSpec {
    pub state: CableState,
    pub caption: String,
    pub alterations: Vec<Alteration>,
}

pub struct SignalFlow {
    pub nodes: Vec<NodeSpec>,
    pub cables: Vec<CableSpec>,
    pub alterations: Vec<Alteration>,
    pub lossy_count: usize,
    pub altered_count: usize,
    pub is_pristine: bool,
    pub is_promotion_lossless: bool,
    pub track_title: Option<String>,
    pub track_artist: Option<String>,
    pub source_quality_line: String,
    pub source_quality: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pristine,
    Lossy,
    Modified,
}

pub struct SignalSummary {
    pub flow: SignalFlow,
    pub verdict: Verdict,
    pub headline: String,
}

pub(super) fn short_rate(hz: Option<u32>) -> String {
    match non_zero(hz) {
        None => "\u{2014}".to_string(),
        Some(hz) if hz.is_multiple_of(1000) => format!("{}k", hz / 1000),
        Some(hz) => format!("{:.1}k", hz as f32 / 1000.),
    }
}

pub(super) fn state_of(alterations: &[Alteration]) -> CableState {
    if alterations.iter().any(|alteration| alteration.is_lossy) {
        CableState::Lossy
    } else if alterations.is_empty() {
        CableState::Pristine
    } else {
        CableState::Altered
    }
}

pub fn build_signal_flow(
    path: Option<&SignalPath>,
    stream_info: Option<&StreamInfo>,
    track: Option<&TidalTrack>,
) -> SignalFlow {
    let alterations = derive_alterations(path);
    let codec = stream_info
        .and_then(|info| info.codec.as_deref())
        .filter(|codec| !codec.is_empty())
        .map(str::to_uppercase);
    let bit_depth = stream_info
        .and_then(|info| info.bit_depth)
        .filter(|bits| *bits > 0);
    let sample_rate = stream_info
        .and_then(|info| info.sample_rate)
        .filter(|rate| *rate > 0);
    let quality = stream_info
        .and_then(|info| info.audio_quality.clone())
        .filter(|quality| !quality.is_empty())
        .or_else(|| track.and_then(|track| track.audio_quality.clone()));
    let quality_line = [
        codec.clone(),
        bit_depth
            .zip(sample_rate)
            .map(|(bits, rate)| format!("{bits}/{}", super::format::format_source_rate(rate))),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    let is_gain_applied =
        alterations.is_user_volume_altered || alterations.is_normalization_altered;
    let (mix_format, mix_rate, mix_detail) = match (path, alterations.is_direct_alsa) {
        (Some(path), true) => (
            non_empty(&path.output_format).map(str::to_string),
            path.output_rate,
            Some(
                if is_gain_applied {
                    "+gain stage"
                } else {
                    "pass-thru"
                }
                .to_string(),
            ),
        ),
        (Some(path), false) if path.os_mixer.is_some() => {
            let mixer = path.os_mixer.as_ref().unwrap();
            (
                Some(mixer.sink_format.clone()),
                mixer.sink_rate,
                Some(match mixer.sink_channels {
                    0 => mixer.server.clone(),
                    channels => format!("{} \u{b7} {channels}ch", mixer.server),
                }),
            )
        }
        _ => (None, None, Some("sw mixer".to_string())),
    };
    let dac = path.and_then(|path| path.dac.as_ref());
    let direct_output = |format: &Option<String>| match alterations.is_direct_alsa {
        true => non_empty(format).map(str::to_string),
        false => None,
    };
    let nodes = vec![
        NodeSpec {
            title: "TIDAL",
            primary: "stream".to_string(),
            secondary: Some(if quality_line.is_empty() {
                "\u{2014}".to_string()
            } else {
                quality_line.clone()
            }),
            tertiary: quality.clone(),
        },
        NodeSpec {
            title: "DECODE",
            primary: display_format(path.and_then(|path| non_empty(&path.decoded_format))),
            secondary: format_rate(path.and_then(|path| path.decoded_rate)),
            tertiary: path
                .and_then(|path| non_zero(path.decoded_channels))
                .map(|channels| format!("{channels}ch")),
        },
        NodeSpec {
            title: "MIX",
            primary: display_format(mix_format.as_deref()),
            secondary: format_rate(mix_rate),
            tertiary: mix_detail,
        },
        NodeSpec {
            title: "DAC",
            primary: display_format(
                dac.map(|dac| dac.format.clone())
                    .or_else(|| path.and_then(|path| direct_output(&path.output_format)))
                    .as_deref(),
            ),
            secondary: format_rate(dac.map(|dac| dac.rate).or_else(|| {
                path.filter(|_| alterations.is_direct_alsa)
                    .and_then(|path| path.output_rate)
            })),
            tertiary: dac.map(|dac| dac.card_name.clone()).or_else(|| match path {
                Some(path) if alterations.is_direct_alsa => {
                    non_zero(path.output_channels).map(|channels| format!("{channels}ch"))
                }
                Some(path) if non_empty(&path.backend).is_some() => {
                    Some("not detected".to_string())
                }
                _ => None,
            }),
        },
    ];
    let source_cable = CableSpec {
        state: CableState::Pristine,
        caption: match &codec {
            Some(codec) => format!("{codec} \u{2192} PCM"),
            None => "lossless decompression".to_string(),
        },
        alterations: Vec::new(),
    };
    let mixer_cable = cable_mixer::build(path, &alterations);
    let dac_cable = cable_dac::build(path, &alterations);
    let cables = vec![source_cable, mixer_cable, dac_cable];
    let all: Vec<Alteration> = cables
        .iter()
        .flat_map(|cable| cable.alterations.iter().cloned())
        .collect();
    let lossy_count = all.iter().filter(|alteration| alteration.is_lossy).count();
    SignalFlow {
        nodes,
        cables,
        altered_count: all.len() - lossy_count,
        alterations: all,
        lossy_count,
        is_pristine: alterations.is_pristine,
        is_promotion_lossless: alterations.is_promotion_lossless,
        track_title: track.map(|track| track.title.clone()),
        track_artist: track.map(format_artist_names),
        source_quality_line: quality_line,
        source_quality: quality,
    }
}

pub fn signal_summary(
    path: Option<&SignalPath>,
    stream_info: Option<&StreamInfo>,
    track: Option<&TidalTrack>,
) -> SignalSummary {
    let flow = build_signal_flow(path, stream_info, track);
    let alterations = derive_alterations(path);
    let is_lossy =
        !alterations.is_pristine && (flow.lossy_count > 0 || alterations.is_format_lossy);
    let verdict = match (alterations.is_pristine, is_lossy) {
        (true, _) => Verdict::Pristine,
        (false, true) => Verdict::Lossy,
        (false, false) => Verdict::Modified,
    };
    let first_lossy = flow
        .alterations
        .iter()
        .find(|alteration| alteration.is_lossy);
    let is_shared_covered = path
        .is_some_and(|path| path.resampled_from.is_some() || path.format_fallback_from.is_some())
        || alterations.is_format_lossy;
    let headline = match first_lossy {
        Some(first) if is_lossy && !is_shared_covered => first
            .headline
            .clone()
            .unwrap_or_else(|| first.reason.clone()),
        _ => signal_headline(path, stream_info),
    };
    SignalSummary {
        flow,
        verdict,
        headline,
    }
}

#[cfg(test)]
mod mixer_tests;
#[cfg(test)]
mod tests;
