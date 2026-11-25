use std::time::Duration;

use reqwest::StatusCode;
use sone_core::SoneError;
use sone_net::proxy_http::ProxiedHttp;
use sone_net::rate_gate::retry_after_or_default;

use crate::OfflineError;

const SEGMENT_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_SEGMENT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;
const PROTECTION_BOXES: [&[u8; 4]; 5] = [b"enca", b"encv", b"sinf", b"pssh", b"tenc"];

pub(super) async fn fetch_segment(http: &ProxiedHttp, url: &str) -> Result<Vec<u8>, OfflineError> {
    fetch_bytes(http, url, MAX_SEGMENT_BYTES).await
}

pub(super) async fn fetch_image(http: &ProxiedHttp, url: &str) -> Result<Vec<u8>, OfflineError> {
    let bytes = fetch_bytes(http, url, MAX_IMAGE_BYTES)
        .await
        .map_err(|error| match error {
            OfflineError::UnsupportedMedia => OfflineError::NotImage,
            error => error,
        })?;
    match is_image(&bytes) {
        true => Ok(bytes),
        false => Err(OfflineError::NotImage),
    }
}

fn is_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(&[0xff, 0xd8, 0xff])
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

async fn fetch_bytes(
    http: &ProxiedHttp,
    url: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, OfflineError> {
    let (generation, client) = http.client_at();
    let client = client.map_err(|e| SoneError::ProxyBlocked { reason: e.cause })?;
    let request = async {
        let response = http.observe_at(generation, client.get(url).send().await);
        read_body(response.map_err(reqwest::Error::without_url)?, max_bytes).await
    };
    tokio::time::timeout(SEGMENT_TIMEOUT, request)
        .await
        .map_err(|_| SoneError::Interrupted("the media server took too long".into()))?
}

async fn read_body(response: reqwest::Response, max_bytes: u64) -> Result<Vec<u8>, OfflineError> {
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
        .is_some_and(|size| size > max_bytes);
    if is_too_large {
        return Err(OfflineError::UnsupportedMedia);
    }
    let mut response = response;
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(reqwest::Error::without_url)?
    {
        if (body.len() + chunk.len()) as u64 > max_bytes {
            return Err(OfflineError::UnsupportedMedia);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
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
