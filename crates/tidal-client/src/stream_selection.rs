use sone_core::SoneError;

use crate::tidal_api::{has_content_protection, StreamInfo, TidalClient};

/// Tidal-correct normalization: 0.8 * min(10^((gain + 4) / 20), 1 / peak)
pub fn compute_norm_gain(replay_gain: Option<f64>, peak_amplitude: Option<f64>) -> f64 {
    match replay_gain {
        Some(rg) => {
            let pre_amp = 4.0;
            let linear = 10.0_f64.powf((rg + pre_amp) / 20.0);
            let peak = peak_amplitude.filter(|&p| p > 0.0).unwrap_or(1.0);
            let sf = linear.min(1.0 / peak);
            0.8 * sf
        }
        None => 1.0,
    }
}

const QUALITY_ORDER: [&str; 5] = ["LOW", "HIGH", "LOSSLESS", "HI_RES", "HI_RES_LOSSLESS"];

/// Tidal quality tiers to try, the highest first, up to `ceiling` (unknown means max) and without
/// Hi-Res unless `has_secret`; always includes "HIGH".
fn quality_tiers(ceiling: &str, has_secret: bool) -> Vec<&'static str> {
    let ceiling_rank = rank_quality(Some(ceiling))
        .filter(|rank| *rank > 0)
        .unwrap_or(QUALITY_ORDER.len() - 1);
    QUALITY_ORDER[1..=ceiling_rank]
        .iter()
        .rev()
        .copied()
        .filter(|&t| has_secret || (t != "HI_RES_LOSSLESS" && t != "HI_RES"))
        .collect()
}

fn rank_quality(quality: Option<&str>) -> Option<usize> {
    QUALITY_ORDER
        .iter()
        .position(|other| Some(*other) == quality)
}

pub async fn resolve_stream_info(
    client: &TidalClient,
    track_id: u64,
    ceiling: &str,
    offers_hi_res: Option<bool>,
) -> Result<StreamInfo, SoneError> {
    let Some(manifest_stream) = resolve_manifest_stream_info(client, track_id, ceiling).await?
    else {
        return resolve_legacy_stream_info(client, track_id, ceiling).await;
    };
    let manifest_rank = rank_quality(manifest_stream.audio_quality.as_deref());
    let best_tier = quality_tiers(ceiling, client.has_client_secret())[0];
    let reaches_catalog_quality =
        offers_hi_res == Some(false) && manifest_rank == rank_quality(Some("LOSSLESS"));
    if manifest_rank >= rank_quality(Some(best_tier)) || reaches_catalog_quality {
        return Ok(manifest_stream);
    }
    match resolve_legacy_stream_info(client, track_id, ceiling).await {
        Ok(legacy_stream) if is_playable_upgrade(&legacy_stream, manifest_rank) => {
            Ok(legacy_stream)
        }
        Ok(_) => Ok(manifest_stream),
        Err(error) => {
            let error = error.log_safe();
            log::warn!("[resolve_stream_info] track {track_id}: legacy stream failed: {error}");
            Ok(manifest_stream)
        }
    }
}

fn is_playable_upgrade(legacy_stream: &StreamInfo, manifest_rank: Option<usize>) -> bool {
    let is_protected = legacy_stream
        .manifest
        .as_deref()
        .is_some_and(has_content_protection);
    !is_protected && rank_quality(legacy_stream.audio_quality.as_deref()) > manifest_rank
}

async fn resolve_manifest_stream_info(
    client: &TidalClient,
    track_id: u64,
    ceiling: &str,
) -> Result<Option<StreamInfo>, SoneError> {
    match client.get_playback_manifest(track_id, ceiling).await {
        Ok(manifest) => {
            let info = manifest.to_stream_info();
            if info.is_none() {
                log::info!(
                    "[resolve_stream_info] track {track_id}: manifest is protected or a preview"
                );
            }
            Ok(info)
        }
        // Legacy would fail the same way: same network path, same client-wide 429 cooldown.
        Err(error) if error.is_network() || error.is_rate_limited() => Err(error),
        Err(error) => {
            let error = error.log_safe();
            log::warn!("[resolve_stream_info] track {track_id}: manifest failed: {error}");
            Ok(None)
        }
    }
}

pub async fn resolve_legacy_stream_info(
    client: &TidalClient,
    track_id: u64,
    ceiling: &str,
) -> Result<StreamInfo, SoneError> {
    // Try quality tiers from highest to lowest.
    // Without client_secret, skip Hi-Res (those credentials typically return
    // encrypted DASH streams that require Widevine). With a secret, the
    // confidential PKCE credentials may return unencrypted Hi-Res BTS streams.
    let has_secret = client.has_client_secret();
    let tiers = quality_tiers(ceiling, has_secret);

    let mut result: Option<StreamInfo> = None;
    let mut last_err: Option<SoneError> = None;
    for &tier in &tiers {
        match client.get_stream_url(track_id, tier).await {
            Ok(info) => {
                result = Some(info);
                break;
            }
            Err(e) if e.is_network() => return Err(e),
            // A rate-limit or a terminal-unplayable answer will not change
            // at a lower tier — over-requesting quality returns 200 with a
            // downgraded audioQuality, never an error. Walking the rest of
            // the cascade only multiplies the request count by 4.
            Err(e) if e.is_rate_limited() || e.is_terminal_unplayable() => return Err(e),
            Err(e) => last_err = Some(e),
        }
    }
    match result {
        Some(info) => Ok(info),
        // `quality_tiers` always yields at least "HIGH", so the loop runs
        // at least once and `last_err` is set on total failure.
        None => Err(last_err.expect("quality_tiers always yields HIGH")),
    }
}

#[cfg(test)]
mod tests {
    use super::quality_tiers;
    use crate::tidal_api::TidalTrack;
    use sone_core::SoneError;

    #[test]
    fn the_catalog_tags_say_whether_a_track_offers_hi_res() {
        let cases = [
            (serde_json::json!({ "tags": ["LOSSLESS"] }), Some(false)),
            (
                serde_json::json!({ "tags": ["LOSSLESS", "HIRES_LOSSLESS"] }),
                Some(true),
            ),
            (
                serde_json::json!({ "tags": ["LOSSLESS", "MQA"] }),
                Some(false),
            ),
            (serde_json::json!({ "tags": [] }), None),
            (serde_json::Value::Null, None),
        ];
        for (metadata, offers_hi_res) in cases {
            let track: TidalTrack = serde_json::from_value(serde_json::json!({
                "id": 1,
                "title": "Song",
                "duration": 1,
                "mediaMetadata": metadata,
            }))
            .unwrap();
            assert_eq!(track.offers_hi_res(), offers_hi_res, "{metadata}");
        }
    }

    #[test]
    fn ceiling_max_with_secret_is_full_cascade() {
        assert_eq!(
            quality_tiers("HI_RES_LOSSLESS", true),
            vec!["HI_RES_LOSSLESS", "HI_RES", "LOSSLESS", "HIGH"]
        );
    }

    #[test]
    fn ceiling_max_without_secret_drops_hires() {
        // Reproduces the legacy no-secret branch exactly.
        assert_eq!(
            quality_tiers("HI_RES_LOSSLESS", false),
            vec!["LOSSLESS", "HIGH"]
        );
    }

    #[test]
    fn ceiling_lossless_caps_below_hires() {
        assert_eq!(quality_tiers("LOSSLESS", true), vec!["LOSSLESS", "HIGH"]);
        assert_eq!(quality_tiers("LOSSLESS", false), vec!["LOSSLESS", "HIGH"]);
    }

    #[test]
    fn ceiling_high_is_only_high() {
        assert_eq!(quality_tiers("HIGH", true), vec!["HIGH"]);
        assert_eq!(quality_tiers("HIGH", false), vec!["HIGH"]);
    }

    #[test]
    fn unknown_ceiling_falls_back_to_max() {
        assert_eq!(
            quality_tiers("GARBAGE", true),
            vec!["HI_RES_LOSSLESS", "HI_RES", "LOSSLESS", "HIGH"]
        );
    }

    #[test]
    fn always_includes_high_so_never_empty() {
        for ceiling in ["HI_RES_LOSSLESS", "LOSSLESS", "HIGH", "GARBAGE"] {
            for has_secret in [true, false] {
                let tiers = quality_tiers(ceiling, has_secret);
                assert!(
                    tiers.contains(&"HIGH"),
                    "ceiling={ceiling} secret={has_secret}"
                );
            }
        }
    }

    #[test]
    fn terminal_and_rate_limited_errors_are_classified() {
        let rl = SoneError::Api {
            status: 429,
            body: String::new(),
        };
        assert!(rl.is_rate_limited());
        assert!(!rl.is_terminal_unplayable());

        let missing = SoneError::Api {
            status: 404,
            body: String::new(),
        };
        assert!(missing.is_terminal_unplayable());
        assert!(!missing.is_rate_limited());

        let gone = SoneError::Api {
            status: 410,
            body: String::new(),
        };
        assert!(gone.is_terminal_unplayable());
        assert!(!gone.is_rate_limited());

        let blocked = SoneError::Api {
            status: 451,
            body: String::new(),
        };
        assert!(blocked.is_terminal_unplayable());
        assert!(!blocked.is_rate_limited());

        let asset = SoneError::Api {
            status: 401,
            body: r#"{"status":401,"subStatus":4005}"#.into(),
        };
        assert!(asset.is_terminal_unplayable());

        let expired = SoneError::Api {
            status: 401,
            body: r#"{"status":401,"subStatus":11003}"#.into(),
        };
        assert!(!expired.is_terminal_unplayable());

        let bare_401 = SoneError::Api {
            status: 401,
            body: String::new(),
        };
        assert!(!bare_401.is_terminal_unplayable());

        let server = SoneError::Api {
            status: 500,
            body: String::new(),
        };
        assert!(!server.is_rate_limited());
        assert!(!server.is_terminal_unplayable());
    }
}

#[cfg(test)]
mod resolve_tests;
