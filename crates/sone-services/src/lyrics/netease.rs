use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;
use sone_net::proxy_http::ProxiedHttp;

use super::credits::remove_credits;
use super::http::fetch_json;
use super::lrc::parse_lrc;
use super::matching::{clean_title, pick_best, Candidate};
use super::yrc::parse_yrc;
use super::{Lyrics, LyricsError, LyricsProvider, ProviderGroup, TrackQuery};

const BASE_URL: &str = "https://music.163.com";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const SEARCH_LIMIT: usize = 5;

#[derive(Debug, Deserialize)]
struct SearchAnswer {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    result: Option<SearchResult>,
}

#[derive(Debug, Deserialize)]
struct SearchResult {
    #[serde(default)]
    songs: Vec<Song>,
}

#[derive(Debug, Deserialize)]
struct Song {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    artists: Vec<Artist>,
    #[serde(default)]
    duration: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct Artist {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct LyricAnswer {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    lrc: Option<LyricBody>,
    #[serde(default)]
    yrc: Option<LyricBody>,
}

#[derive(Debug, Deserialize)]
struct LyricBody {
    #[serde(default)]
    lyric: Option<String>,
}

impl LyricBody {
    fn read(body: Option<LyricBody>) -> Option<String> {
        body?.lyric.filter(|text| !text.trim().is_empty())
    }
}

pub struct NeteaseProvider {
    http: ProxiedHttp,
    base_url: String,
    timeout: Duration,
}

impl NeteaseProvider {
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

    async fn find_song_id(
        &self,
        client: &reqwest::Client,
        query: &TrackQuery,
    ) -> Result<Option<u64>, LyricsError> {
        let params = [
            (
                "s",
                format!("{} {}", query.artist, clean_title(&query.title)),
            ),
            ("type", "1".to_string()),
            ("limit", SEARCH_LIMIT.to_string()),
            ("offset", "0".to_string()),
        ];
        let url = format!("{}/api/search/get", self.base_url);
        let Some(answer) =
            fetch_json::<SearchAnswer>(client, "NetEase", &url, &params, self.timeout).await?
        else {
            return Ok(None);
        };
        check_code("NetEase", answer.code)?;
        let songs = answer.result.map(|result| result.songs).unwrap_or_default();
        let artists: Vec<String> = songs
            .iter()
            .map(|song| {
                let names: Vec<&str> = song.artists.iter().map(|a| a.name.as_str()).collect();
                names.join(" ")
            })
            .collect();
        let candidates: Vec<Candidate<'_>> = songs
            .iter()
            .zip(&artists)
            .map(|(song, artist)| Candidate {
                title: &song.name,
                artist,
                duration_secs: song.duration.unwrap_or_default() / 1000.,
                is_synced: true,
            })
            .collect();
        Ok(pick_best(query, &candidates).map(|index| songs[index].id))
    }
}

fn check_code(label: &str, code: Option<i64>) -> Result<(), LyricsError> {
    match code {
        None | Some(200) => Ok(()),
        Some(code) => Err(LyricsError(format!("{label} answered code {code}"))),
    }
}

#[async_trait]
impl LyricsProvider for NeteaseProvider {
    fn name(&self) -> &str {
        "NetEase"
    }

    fn group(&self) -> ProviderGroup {
        ProviderGroup::Unofficial
    }

    async fn fetch(&self, query: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
        let client = self
            .http
            .client()
            .map_err(|reason| LyricsError(reason.to_string()))?;
        let Some(song_id) = self.find_song_id(&client, query).await? else {
            return Ok(None);
        };
        let params = [
            ("id", song_id.to_string()),
            ("lv", "-1".to_string()),
            ("kv", "-1".to_string()),
            ("tv", "-1".to_string()),
            ("yv", "-1".to_string()),
        ];
        let url = format!("{}/api/song/lyric", self.base_url);
        let Some(answer) =
            fetch_json::<LyricAnswer>(&client, "NetEase", &url, &params, self.timeout).await?
        else {
            return Ok(None);
        };
        check_code("NetEase", answer.code)?;
        let words = LyricBody::read(answer.yrc).map(|yrc| remove_credits(parse_yrc(&yrc)));
        let lines = match words.filter(|lines| !lines.is_empty()) {
            Some(lines) => lines,
            None => LyricBody::read(answer.lrc)
                .map(|lrc| remove_credits(parse_lrc(&lrc)))
                .unwrap_or_default(),
        };
        let lyrics = Lyrics {
            provider: Some("NetEase".into()),
            group: ProviderGroup::Unofficial,
            lines,
            ..Lyrics::default()
        };
        Ok((!lyrics.is_empty()).then_some(lyrics))
    }
}
