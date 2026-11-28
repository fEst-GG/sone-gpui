use std::time::Duration;

use reqwest::StatusCode;
use serde::Deserialize;

use super::LyricsError;

pub(super) const USER_AGENT: &str = concat!(
    "SONE/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/fEst-GG/sone-gpui)"
);

pub(super) async fn fetch_json<T: for<'de> Deserialize<'de>>(
    client: &reqwest::Client,
    label: &str,
    url: &str,
    params: &[(&str, String)],
    timeout: Duration,
) -> Result<Option<T>, LyricsError> {
    let response = client
        .get(url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .query(params)
        .timeout(timeout)
        .send()
        .await
        .map_err(|error| LyricsError(format!("{label} request failed: {error}")))?;
    match response.status() {
        StatusCode::NOT_FOUND => return Ok(None),
        status if !status.is_success() => {
            return Err(LyricsError(format!("{label} answered {status}")))
        }
        _ => {}
    }
    let body = response
        .bytes()
        .await
        .map_err(|error| LyricsError(format!("{label} body failed: {error}")))?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|error| LyricsError(format!("{label} answer is not lyrics: {error}")))
}
