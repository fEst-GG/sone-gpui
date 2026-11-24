use sone_core::SoneError;

use super::transport::check_status;
use super::{TidalClient, TIDAL_CLIENT_VERSION};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conditional<T> {
    NotModified,
    Modified { value: T, etag: Option<String> },
}

impl TidalClient {
    pub(super) async fn get_conditional(
        &self,
        url: &str,
        query: &[(&str, &str)],
        etag: Option<&str>,
    ) -> Result<Conditional<String>, SoneError> {
        let country_code = self.country_code();
        let response = self
            .execute(|client| {
                let mut request = client.get(url).query(query).query(&[
                    ("countryCode", country_code.as_str()),
                    ("locale", "en_US"),
                    ("deviceType", "BROWSER"),
                ]);
                if let Some(etag) = etag {
                    request = request.header("If-None-Match", etag);
                }
                if url.starts_with(&self.base_urls.api_v2) {
                    request = request.header("x-tidal-client-version", TIDAL_CLIENT_VERSION);
                }
                request
            })
            .await?;
        if response.status() == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(Conditional::NotModified);
        }
        let etag = read_etag(&response);
        let value = check_status(response).await?;
        Ok(Conditional::Modified { value, etag })
    }
}

pub(super) fn read_etag(response: &reqwest::Response) -> Option<String> {
    response
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}
