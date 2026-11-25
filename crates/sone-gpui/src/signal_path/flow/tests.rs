use serde_json::{json, Value};
use sone_audio::signal_path::SignalPath;

use super::{build_signal_flow, signal_summary, SignalFlow, Verdict};

pub(super) fn naos() -> Value {
    json!({
        "cardIndex": 3,
        "cardName": "USB-Audio - NAOS MICRO at usb-0000:00:14.0-2, high speed",
        "pcmDevice": "hw:CARD=MICRO,DEV=0",
        "format": "S32_LE",
        "rate": 44100,
        "channels": 2,
        "periodSize": 1024,
        "bufferSize": 4096,
        "state": "Active",
    })
}

pub(super) fn mixer() -> Value {
    json!({
        "server": "PipeWire",
        "defaultSinkName": "effect_input.bs2b",
        "sinkName": "effect_input.bs2b",
        "sinkFormat": "float32le",
        "sinkRate": 44100,
        "sinkChannels": 2,
        "sinkVolume": 1.0,
        "sinkVolumePercent": 100,
        "sinkMuted": false,
        "virtualRoute": [
            { "name": "bs2b", "rate": 44100 },
            { "name": "True Stereo BRIR", "rate": 44100 },
        ],
        "deviceRate": 44100,
    })
}

pub(super) fn make_path(over: Value) -> SignalPath {
    let mut path = json!({
        "backend": "Normal",
        "decodedFormat": "S16LE",
        "decodedRate": 44100,
        "decodedChannels": 2,
        "outputFormat": "S16LE",
        "outputRate": 44100,
        "outputChannels": 2,
        "outputDevice": null,
        "exclusiveMode": false,
        "bitPerfect": false,
        "volumeNormalization": false,
        "userVolume": 1.0,
        "normGainFactor": 1.0,
        "resampledFrom": null,
        "resampledTo": null,
        "promotedFrom": null,
        "promotedTo": null,
        "formatFallbackFrom": null,
        "formatFallbackTo": null,
        "dac": naos(),
        "osMixer": mixer(),
    });
    for (key, value) in over.as_object().unwrap() {
        path[key] = value.clone();
    }
    serde_json::from_value(path).unwrap()
}

pub(super) fn mixer_with(over: Value) -> Value {
    let mut mixer = mixer();
    for (key, value) in over.as_object().unwrap() {
        mixer[key] = value.clone();
    }
    mixer
}

pub(super) fn dac_with(over: Value) -> Value {
    let mut dac = naos();
    for (key, value) in over.as_object().unwrap() {
        dac[key] = value.clone();
    }
    dac
}

pub(super) fn flow_of(over: Value) -> SignalFlow {
    build_signal_flow(Some(&make_path(over)), None, None)
}

pub(super) fn labels(flow: &SignalFlow) -> Vec<&'static str> {
    flow.alterations.iter().map(|a| a.label).collect()
}

pub(super) fn find<'a>(flow: &'a SignalFlow, label: &str) -> &'a super::Alteration {
    flow.alterations
        .iter()
        .find(|alteration| alteration.label == label)
        .unwrap_or_else(|| panic!("no {label}"))
}

pub(super) fn node_text(flow: &SignalFlow, title: &str) -> String {
    let node = flow.nodes.iter().find(|node| node.title == title).unwrap();
    format!(
        "{}|{}|{}",
        node.primary,
        node.secondary.clone().unwrap_or_default(),
        node.tertiary.clone().unwrap_or_default()
    )
}

pub(super) fn shared(mixer_rate: u32, over: Value) -> SignalPath {
    let mut base = json!({
        "decodedFormat": "S24_32LE",
        "decodedRate": 192000,
        "outputFormat": "S24_32LE",
        "outputRate": 192000,
        "dac": dac_with(json!({ "rate": mixer_rate })),
        "osMixer": mixer_with(json!({
            "sinkFormat": "s32le",
            "sinkRate": mixer_rate,
            "deviceRate": mixer_rate,
            "virtualRoute": [],
        })),
    });
    for (key, value) in over.as_object().unwrap() {
        base[key] = value.clone();
    }
    make_path(base)
}

#[test]
fn a_pipewire_resample_is_lossy_and_named() {
    let summary = signal_summary(Some(&shared(48000, json!({}))), None, None);
    assert_eq!(summary.verdict, Verdict::Lossy);
    assert_eq!(
        summary.headline,
        "Resampled 192 kHz \u{2192} 48 kHz by PipeWire"
    );
    assert_eq!(summary.flow.lossy_count, 1);
    assert_eq!(
        summary.flow.alterations[0].short.as_deref(),
        Some("S24_32LE/192 kHz \u{2192} S32LE/48 kHz")
    );
}

#[test]
fn a_lossless_shared_path_is_modified() {
    let summary = signal_summary(Some(&shared(192000, json!({}))), None, None);
    assert_eq!(summary.verdict, Verdict::Modified);
    assert_eq!(summary.headline, "Routed through PipeWire");
}

#[test]
fn a_muted_mixer_is_lossy() {
    let path = shared(
        192000,
        json!({ "osMixer": mixer_with(json!({
            "sinkFormat": "s32le", "sinkRate": 192000, "deviceRate": 192000,
            "virtualRoute": [], "sinkMuted": true,
        })) }),
    );
    let summary = signal_summary(Some(&path), None, None);
    assert_eq!(summary.verdict, Verdict::Lossy);
    assert_eq!(summary.headline, "PipeWire has the output muted");
}

#[test]
fn the_writers_own_resample_keeps_its_headline() {
    let path = shared(
        192000,
        json!({
            "backend": "DirectAlsa", "exclusiveMode": true, "osMixer": null,
            "resampledFrom": 192000, "resampledTo": 96000,
            "dac": dac_with(json!({ "format": "S32_LE", "rate": 96000 })),
        }),
    );
    let summary = signal_summary(Some(&path), None, None);
    assert_eq!(summary.verdict, Verdict::Lossy);
    assert_eq!(summary.headline, "Resampled 192 kHz \u{2192} 96 kHz");
}

#[test]
fn a_direct_exclusive_path_with_every_bit_intact_is_pristine() {
    let path = shared(
        192000,
        json!({
            "backend": "DirectAlsa", "exclusiveMode": true, "bitPerfect": true, "osMixer": null,
            "dac": dac_with(json!({ "format": "S24_LE", "rate": 192000 })),
        }),
    );
    let summary = signal_summary(Some(&path), None, None);
    assert_eq!(summary.verdict, Verdict::Pristine);
}
