use std::time::Duration;

use async_trait::async_trait;
use reqwest::StatusCode;
use serde::Deserialize;
use sone_net::proxy_http::ProxiedHttp;

use super::lrc::parse_lrc;
use super::matching::{clean_title, pick_best, Candidate};
use super::{Lyrics, LyricsError, LyricsProvider, ProviderGroup, TrackQuery};

const BASE_URL: &str = "https://lrclib.net";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const USER_AGENT: &str = concat!(
    "SONE/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/fEst-GG/sone-gpui)"
);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(default)]
    track_name: String,
    #[serde(default)]
    artist_name: String,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    synced_lyrics: Option<String>,
}

impl Record {
    fn is_synced(&self) -> bool {
        self.synced_lyrics
            .as_deref()
            .is_some_and(|text| !text.trim().is_empty())
    }

    fn into_lyrics(self) -> Option<Lyrics> {
        if self.instrumental {
            return None;
        }
        let lyrics = Lyrics {
            provider: Some("LRCLIB".into()),
            group: ProviderGroup::Extra,
            text: self.plain_lyrics.filter(|text| !text.trim().is_empty()),
            lines: self
                .synced_lyrics
                .as_deref()
                .map(parse_lrc)
                .unwrap_or_default(),
            is_right_to_left: false,
        };
        (!lyrics.is_empty()).then_some(lyrics)
    }
}

pub struct LrclibProvider {
    http: ProxiedHttp,
    base_url: String,
    timeout: Duration,
}

impl LrclibProvider {
    pub fn new(http: ProxiedHttp) -> Self {
        Self {
            http,
            base_url: BASE_URL.to_string(),
            timeout: REQUEST_TIMEOUT,
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        client: &reqwest::Client,
        path: &str,
        params: &[(&str, String)],
    ) -> Result<Option<T>, LyricsError> {
        let response = client
            .get(format!("{}{path}", self.base_url))
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .query(params)
            .timeout(self.timeout)
            .send()
            .await
            .map_err(|error| LyricsError(format!("LRCLIB request failed: {error}")))?;
        match response.status() {
            StatusCode::NOT_FOUND => return Ok(None),
            status if !status.is_success() => {
                return Err(LyricsError(format!("LRCLIB answered {status}")))
            }
            _ => {}
        }
        let body = response
            .bytes()
            .await
            .map_err(|error| LyricsError(format!("LRCLIB body failed: {error}")))?;
        serde_json::from_slice(&body)
            .map(Some)
            .map_err(|error| LyricsError(format!("LRCLIB answer is not lyrics: {error}")))
    }

    async fn search(
        &self,
        client: &reqwest::Client,
        query: &TrackQuery,
        title: &str,
    ) -> Result<Option<Record>, LyricsError> {
        let params = [
            ("track_name", title.to_string()),
            ("artist_name", query.artist.clone()),
        ];
        let Some(records) = self
            .get_json::<Vec<Record>>(client, "/api/search", &params)
            .await?
        else {
            return Ok(None);
        };
        let candidates: Vec<Candidate<'_>> = records
            .iter()
            .map(|record| Candidate {
                title: &record.track_name,
                artist: &record.artist_name,
                duration_secs: record.duration.unwrap_or_default(),
                is_synced: record.is_synced(),
            })
            .collect();
        let best = pick_best(query, &candidates);
        Ok(best.and_then(|index| records.into_iter().nth(index)))
    }
}

#[async_trait]
impl LyricsProvider for LrclibProvider {
    fn name(&self) -> &str {
        "LRCLIB"
    }

    fn group(&self) -> ProviderGroup {
        ProviderGroup::Extra
    }

    async fn fetch(&self, query: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
        let client = self
            .http
            .client()
            .map_err(|reason| LyricsError(reason.to_string()))?;
        let title = clean_title(&query.title);
        let mut params = vec![
            ("track_name", title.clone()),
            ("artist_name", query.artist.clone()),
        ];
        if let Some(album) = query.album.as_ref().filter(|album| !album.is_empty()) {
            params.push(("album_name", album.clone()));
        }
        if query.duration_secs > 0 {
            params.push(("duration", query.duration_secs.to_string()));
        }
        let record = match self
            .get_json::<Record>(&client, "/api/get", &params)
            .await?
        {
            Some(record) => Some(record),
            None => self.search(&client, query, &title).await?,
        };
        Ok(record.and_then(Record::into_lyrics))
    }
}
