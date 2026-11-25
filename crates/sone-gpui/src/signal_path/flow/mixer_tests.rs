use serde_json::json;

use super::tests::{dac_with, find, flow_of, labels, mixer_with, node_text};
use super::{signal_summary, Verdict};
use crate::signal_path::flow::tests::shared;

#[test]
fn equal_stream_and_device_rates_through_a_filter_chain_are_not_a_resample() {
    let flow = flow_of(json!({}));
    assert_eq!(flow.lossy_count, 0);
    assert!(find(&flow, "MIX CONVERSION")
        .reason
        .contains("widened/repacked the stream into its internal mix format"));
    assert_eq!(
        find(&flow, "VIRTUAL ROUTING").detail,
        "bs2b (44.1k) \u{2192} True Stereo BRIR (44.1k)"
    );
}

#[test]
fn an_unknown_mixer_rate_makes_no_rate_claim() {
    let flow = flow_of(json!({
        "dac": null,
        "osMixer": mixer_with(json!({
            "sinkRate": null, "deviceRate": null,
            "virtualRoute": [{ "name": "bs2b", "rate": null }, { "name": "True Stereo BRIR", "rate": null }],
        })),
    }));
    assert_eq!(flow.lossy_count, 0);
    assert!(flow
        .alterations
        .iter()
        .all(|a| !a.reason.contains("resampled")));
}

#[test]
fn a_stream_the_mixer_does_not_know_makes_no_claims() {
    let flow = flow_of(json!({
        "dac": null,
        "osMixer": mixer_with(json!({
            "sinkFormat": "", "sinkChannels": 0, "sinkRate": null, "deviceRate": null,
            "virtualRoute": [],
        })),
    }));
    assert!(!labels(&flow).contains(&"MIX CONVERSION"));
    assert_eq!(flow.lossy_count, 0);
    assert_eq!(node_text(&flow, "MIX"), "\u{2014}||PipeWire");
}

#[test]
fn a_real_resample_into_the_mixer_is_flagged() {
    let flow = flow_of(json!({
        "dac": dac_with(json!({ "rate": 48000 })),
        "osMixer": mixer_with(json!({ "sinkRate": 48000, "virtualRoute": [] })),
    }));
    assert_eq!(flow.lossy_count, 1);
    assert!(find(&flow, "MIX CONVERSION")
        .reason
        .contains("resampled the stream to its internal mix rate"));
}

#[test]
fn a_resample_inside_the_virtual_route_is_flagged_with_the_hop_after_it() {
    let flow = flow_of(json!({
        "osMixer": mixer_with(json!({
            "virtualRoute": [{ "name": "bs2b", "rate": 44100 }, { "name": "Convolver", "rate": 48000 }],
        })),
    }));
    assert_eq!(flow.lossy_count, 2);
    assert_eq!(
        find(&flow, "VIRTUAL ROUTING").detail,
        "bs2b (44.1k) \u{2192} Convolver (48k)"
    );
    assert!(labels(&flow).contains(&"ROUTE RESAMPLE"));
}

#[test]
fn every_rate_change_inside_the_route_counts() {
    let flow = flow_of(json!({
        "osMixer": mixer_with(json!({
            "sinkRate": 48000,
            "virtualRoute": [
                { "name": "A", "rate": 48000 },
                { "name": "B", "rate": 44100 },
                { "name": "C", "rate": 48000 },
            ],
        })),
    }));
    assert_eq!(flow.lossy_count, 4);
}

#[test]
fn a_rate_change_across_an_unknown_hop_still_counts() {
    let flow = flow_of(json!({
        "dac": null,
        "osMixer": mixer_with(json!({
            "sinkRate": 48000, "deviceRate": null,
            "virtualRoute": [
                { "name": "A", "rate": 48000 },
                { "name": "B", "rate": null },
                { "name": "C", "rate": 44100 },
            ],
        })),
    }));
    assert_eq!(flow.lossy_count, 2);
}

#[test]
fn the_route_is_compared_to_the_device_rate_when_hw_params_are_missing() {
    let flow = flow_of(json!({
        "dac": null,
        "osMixer": mixer_with(json!({
            "sinkRate": 48000, "deviceRate": 44100,
            "virtualRoute": [{ "name": "Echo Cancel", "rate": 48000 }],
        })),
    }));
    assert_eq!(flow.lossy_count, 2);
    assert!(find(&flow, "OS-LAYER CONVERSION")
        .reason
        .contains("resampled the stream before it reached the device"));
}

#[test]
fn a_fixed_rate_hop_counts_its_resample_in_and_out_once_each() {
    let flow = flow_of(json!({
        "osMixer": mixer_with(json!({
            "sinkRate": 48000,
            "virtualRoute": [{ "name": "Echo Cancel", "rate": 48000 }],
        })),
    }));
    assert_eq!(flow.lossy_count, 2);
}

#[test]
fn sixteen_bit_to_a_sixteen_bit_device_over_a_direct_route_is_not_lossy() {
    let flow = flow_of(json!({
        "dac": dac_with(json!({ "format": "S16_LE" })),
        "osMixer": mixer_with(json!({ "sinkName": "alsa_output.naos", "virtualRoute": [] })),
    }));
    assert!(!find(&flow, "OS-LAYER CONVERSION").is_lossy);
    assert_eq!(flow.lossy_count, 0);
}

#[test]
fn sixteen_bit_to_a_sixteen_bit_device_via_a_virtual_sink_is_lossy() {
    let flow = flow_of(json!({ "dac": dac_with(json!({ "format": "S16_LE" })) }));
    assert!(find(&flow, "OS-LAYER CONVERSION").is_lossy);
    assert!(find(&flow, "OS-LAYER CONVERSION")
        .reason
        .contains("reduced bit depth before it reached ALSA"));
}

#[test]
fn sixteen_bit_to_a_sixteen_bit_device_with_an_os_volume_is_lossy() {
    let flow = flow_of(json!({
        "dac": dac_with(json!({ "format": "S16_LE" })),
        "osMixer": mixer_with(json!({
            "sinkName": "alsa_output.naos", "virtualRoute": [],
            "sinkVolume": 0.5, "sinkVolumePercent": 79,
        })),
    }));
    assert!(find(&flow, "OS-LAYER CONVERSION").is_lossy);
}

#[test]
fn sixteen_bit_to_a_sixteen_bit_device_after_a_mixer_resample_is_lossy() {
    let flow = flow_of(json!({
        "dac": dac_with(json!({ "format": "S16_LE", "rate": 48000 })),
        "osMixer": mixer_with(json!({
            "sinkName": "alsa_output.naos", "sinkRate": 48000, "virtualRoute": [],
        })),
    }));
    assert!(find(&flow, "OS-LAYER CONVERSION").is_lossy);
}

#[test]
fn twenty_four_bit_to_a_sixteen_bit_device_is_lossy() {
    let flow = flow_of(json!({
        "decodedFormat": "S24_32LE", "outputFormat": "S24_32LE",
        "dac": dac_with(json!({ "format": "S16_LE" })),
    }));
    assert!(find(&flow, "OS-LAYER CONVERSION")
        .reason
        .contains("reduced bit depth before it reached ALSA"));
}

#[test]
fn the_dac_node_shows_the_detected_device_never_the_pipeline_caps_in_normal_mode() {
    let undetected = flow_of(json!({
        "dac": null,
        "osMixer": mixer_with(json!({ "sinkRate": null, "deviceRate": null })),
    }));
    assert_eq!(node_text(&undetected, "DAC"), "\u{2014}||not detected");
    assert_eq!(
        node_text(&flow_of(json!({})), "DAC"),
        "S32LE|44.1 kHz|USB-Audio - NAOS MICRO at usb-0000:00:14.0-2, high speed"
    );
}

#[test]
fn a_direct_alsa_dac_falls_back_to_the_pipeline_caps_and_ignores_the_mixer() {
    let flow = flow_of(json!({
        "backend": "DirectAlsa", "exclusiveMode": true,
        "outputFormat": "S24_32LE", "outputRate": 96000, "dac": null,
    }));
    assert_eq!(node_text(&flow, "DAC"), "S24_32LE|96 kHz|2ch");
    assert!(!labels(&flow).contains(&"VIRTUAL ROUTING"));
}

#[test]
fn a_direct_device_route_has_no_virtual_routing_and_no_lossy_stage() {
    let flow = flow_of(json!({
        "osMixer": mixer_with(json!({
            "sinkName": "alsa_output.naos", "sinkFormat": "s32le", "virtualRoute": [],
        })),
    }));
    assert!(!labels(&flow).contains(&"VIRTUAL ROUTING"));
    assert_eq!(flow.lossy_count, 0);
}

#[test]
fn a_direct_path_without_exclusive_access_is_never_pristine() {
    let path = shared(
        192000,
        json!({
            "backend": "DirectAlsa", "exclusiveMode": false, "osMixer": null,
            "dac": dac_with(json!({ "format": "S24_LE", "rate": 192000 })),
        }),
    );
    assert_eq!(
        signal_summary(Some(&path), None, None).verdict,
        Verdict::Modified
    );
}
