use sone_core::SoneError;

use crate::tidal_api::{StreamInfo, TidalClient};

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

/// Tidal quality tiers to try, the highest first, up to `ceiling` (unknown means max) and without
/// Hi-Res unless `has_secret`; always includes "HIGH".
fn quality_tiers(ceiling: &str, has_secret: bool) -> Vec<&'static str> {
    const ORDER: [&str; 4] = ["HI_RES_LOSSLESS", "HI_RES", "LOSSLESS", "HIGH"];
    let ceiling_idx = ORDER.iter().position(|&t| t == ceiling).unwrap_or(0);
    ORDER
        .iter()
        .enumerate()
        .filter(|(i, _)| *i >= ceiling_idx)
        .filter(|(_, &t)| has_secret || (t != "HI_RES_LOSSLESS" && t != "HI_RES"))
        .map(|(_, &t)| t)
        .collect()
}

pub async fn resolve_stream_info(
    client: &mut TidalClient,
    track_id: u64,
    ceiling: &str,
) -> Result<StreamInfo, SoneError> {
    // Try quality tiers from highest to lowest.
    // Without client_secret, skip Hi-Res (those credentials typically return
    // encrypted DASH streams that require Widevine). With a secret, the
    // confidential PKCE credentials may return unencrypted Hi-Res BTS streams.
    let has_secret = !client.client_secret.is_empty();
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
    use sone_core::SoneError;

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
