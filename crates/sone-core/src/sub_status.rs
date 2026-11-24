/// Playback-info sub-statuses occupy the 4xxx range. Auth failures use a
/// different namespace (11002/11003 for the token, 6001 for the session, 1002
/// pending), so a 4xxx code on a 401 is never fixed by refreshing the token.
const PLAYBACKINFO_SUB_STATUS_RANGE: std::ops::RangeInclusive<u64> = 4000..=4999;

/// Sub-statuses meaning "this track will not play, move on". Deliberately
/// excludes 4006 (streaming privileges lost — recovers) and 4033 (subscription
/// up-sell — the user can fix it), which must NOT delete the track.
const TERMINAL_SUB_STATUSES: &[u64] = &[4005, 4010, 4030, 4031, 4032, 4034, 4035];

fn sub_status(body: &str) -> Option<u64> {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("subStatus").cloned())
        .and_then(|s| match s.as_u64() {
            Some(n) => Some(n),
            // A float-encoded whole number (4005.0) is still a sub-status; the
            // frontend's `typeof sub === "number"` accepts it, so we must too.
            None => s
                .as_f64()
                .filter(|f| f.is_finite() && f.fract() == 0.0 && *f >= 0.0)
                .map(|f| f as u64),
        })
}

/// True when a response body carries a playback-info sub-status. Drives the
/// "do not refresh the token" decision.
pub fn is_playbackinfo_sub_status(body: &str) -> bool {
    sub_status(body).is_some_and(|s| PLAYBACKINFO_SUB_STATUS_RANGE.contains(&s))
}

/// True when the sub-status means the track itself is unplayable.
pub(crate) fn is_terminal_sub_status(body: &str) -> bool {
    sub_status(body).is_some_and(|s| TERMINAL_SUB_STATUSES.contains(&s))
}

#[cfg(test)]
mod sub_status_tests {
    use super::{is_playbackinfo_sub_status, is_terminal_sub_status};

    #[test]
    fn terminal_codes_are_terminal() {
        for code in [4005u64, 4010, 4030, 4031, 4032, 4034, 4035] {
            let body = format!(r#"{{"status":401,"subStatus":{}}}"#, code);
            assert!(is_terminal_sub_status(&body), "{} should be terminal", code);
            assert!(is_playbackinfo_sub_status(&body));
        }
    }

    #[test]
    fn retryable_playbackinfo_codes_are_not_terminal() {
        // 4006 = privileges lost, 4033 = subscription up-sell. Both recover.
        for code in [4006u64, 4033] {
            let body = format!(r#"{{"status":401,"subStatus":{}}}"#, code);
            assert!(
                !is_terminal_sub_status(&body),
                "{} must not be terminal",
                code
            );
            // …but still must NOT trigger a token refresh.
            assert!(is_playbackinfo_sub_status(&body));
        }
    }

    #[test]
    fn auth_sub_statuses_and_junk_are_neither() {
        for body in [
            r#"{"status":401,"subStatus":11003}"#,
            r#"{"status":401,"subStatus":6001}"#,
            r#"{"subStatus":"4005"}"#, // string-typed, not a number
            "",
            "not json",
        ] {
            assert!(!is_playbackinfo_sub_status(body), "{body}");
            assert!(!is_terminal_sub_status(body), "{body}");
        }
    }

    #[test]
    fn float_encoded_sub_status_is_terminal() {
        // serde_json reads 4005.0 as f64, so as_u64() alone says None while the
        // frontend's `typeof sub === "number"` accepts it. Keep the two agreeing.
        let body = r#"{"status":401,"subStatus":4005.0}"#;
        assert!(is_terminal_sub_status(body));
        assert!(is_playbackinfo_sub_status(body));
    }
}
