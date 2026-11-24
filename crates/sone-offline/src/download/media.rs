use std::time::Duration;

use reqwest::StatusCode;
use sone_core::SoneError;
use sone_net::proxy_http::ProxiedHttp;
use sone_net::rate_gate::retry_after_or_default;

use crate::OfflineError;

const SEGMENT_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_SEGMENT_BYTES: u64 = 64 * 1024 * 1024;
const PROTECTION_BOXES: [&[u8; 4]; 5] = [b"enca", b"encv", b"sinf", b"pssh", b"tenc"];

pub(super) async fn fetch_segment(http: &ProxiedHttp, url: &str) -> Result<Vec<u8>, OfflineError> {
    let (generation, client) = http.client_at();
    let client = client.map_err(|e| SoneError::ProxyBlocked { reason: e.cause })?;
    let request = async {
        let response = http.observe_at(generation, client.get(url).send().await);
        read_segment(response.map_err(reqwest::Error::without_url)?).await
    };
    tokio::time::timeout(SEGMENT_TIMEOUT, request)
        .await
        .map_err(|_| SoneError::Interrupted("a segment took too long".into()))?
}

async fn read_segment(response: reqwest::Response) -> Result<Vec<u8>, OfflineError> {
    match response.status() {
        StatusCode::OK => {}
        StatusCode::TOO_MANY_REQUESTS => {
            return Err(OfflineError::RateLimited {
                retry_secs: retry_after_or_default(response.headers()),
            })
        }
        status => return Err(OfflineError::MediaStatus(status.as_u16())),
    }
    let is_too_large = response
        .content_length()
        .is_some_and(|size| size > MAX_SEGMENT_BYTES);
    if is_too_large {
        return Err(OfflineError::UnsupportedMedia);
    }
    let body = response.bytes().await;
    Ok(body.map_err(reqwest::Error::without_url)?.to_vec())
}

impl From<reqwest::Error> for OfflineError {
    fn from(error: reqwest::Error) -> Self {
        Self::Api(error.into())
    }
}

pub(super) fn check_init_segment(bytes: &[u8]) -> Result<(), OfflineError> {
    let is_protected = bytes
        .windows(4)
        .any(|window| PROTECTION_BOXES.iter().any(|kind| window == &kind[..]));
    if is_protected {
        return Err(OfflineError::Protected);
    }
    if bytes.get(4..8) != Some(b"ftyp") {
        return Err(OfflineError::UnsupportedMedia);
    }
    Ok(())
}
