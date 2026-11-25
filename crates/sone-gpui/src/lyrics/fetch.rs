use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui_kit::{App, Global};
use serde_json::Value;
use tidal_client::tidal_api::TidalClient;

use super::lrc::{parse_lrc, LrcLine};
use crate::pages::loading::PageError;

const CACHE_TTL: Duration = Duration::from_secs(2 * 60 * 60);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lyrics {
    pub provider: Option<String>,
    pub text: Option<String>,
    pub lines: Vec<LrcLine>,
    pub is_right_to_left: bool,
}

impl Lyrics {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.text.as_deref().is_none_or(str::is_empty)
    }
}

pub async fn fetch_lyrics(client: TidalClient, track_id: u64) -> Result<Lyrics, PageError> {
    let lyrics = client.get_track_lyrics(track_id).await?;
    Ok(read_lyrics(&serde_json::to_value(lyrics)?))
}

fn read_lyrics(value: &Value) -> Lyrics {
    let read_text = |key: &str| value.get(key).and_then(Value::as_str);
    Lyrics {
        provider: read_text("lyricsProvider").map(str::to_string),
        text: read_text("lyrics").map(str::to_string),
        lines: read_text("subtitles").map(parse_lrc).unwrap_or_default(),
        is_right_to_left: value
            .get("isRightToLeft")
            .and_then(Value::as_bool)
            .unwrap_or_default(),
    }
}

#[derive(Default)]
pub struct LyricsCache(HashMap<u64, (Instant, Lyrics)>);

impl Global for LyricsCache {}

impl LyricsCache {
    pub fn read(track_id: u64, cx: &mut App) -> Option<Lyrics> {
        cx.default_global::<Self>().get(track_id, Instant::now())
    }

    pub fn store(track_id: u64, lyrics: Lyrics, cx: &mut App) {
        cx.default_global::<Self>()
            .insert(track_id, lyrics, Instant::now());
    }

    fn get(&self, track_id: u64, now: Instant) -> Option<Lyrics> {
        let (stored_at, lyrics) = self.0.get(&track_id)?;
        (now.saturating_duration_since(*stored_at) < CACHE_TTL).then(|| lyrics.clone())
    }

    fn insert(&mut self, track_id: u64, lyrics: Lyrics, now: Instant) {
        self.0
            .retain(|_, (stored_at, _)| now.saturating_duration_since(*stored_at) < CACHE_TTL);
        self.0.insert(track_id, (now, lyrics));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use std::time::{Duration, Instant};

    use super::{read_lyrics, Lyrics, LyricsCache, CACHE_TTL};
    use crate::lyrics::LrcLine;

    #[test]
    fn the_answer_is_split_into_synced_lines_plain_text_provider_and_direction() {
        let lyrics = read_lyrics(&json!({
            "lyricsProvider": "Musixmatch",
            "lyrics": "one\ntwo",
            "subtitles": "[00:01.00] one",
            "isRightToLeft": true,
        }));
        assert_eq!(
            lyrics,
            Lyrics {
                provider: Some("Musixmatch".into()),
                text: Some("one\ntwo".into()),
                lines: vec![LrcLine {
                    time_secs: 1.,
                    text: "one".into()
                }],
                is_right_to_left: true,
            }
        );
    }

    #[test]
    fn lyrics_without_lines_or_text_are_empty() {
        assert!(read_lyrics(&json!({})).is_empty());
        assert!(read_lyrics(&json!({ "lyrics": "", "subtitles": "junk" })).is_empty());
        assert!(!read_lyrics(&json!({ "lyrics": "a" })).is_empty());
        assert!(!read_lyrics(&json!({ "subtitles": "[00:01.00] a" })).is_empty());
    }

    #[test]
    fn cached_lyrics_expire_and_are_dropped_by_the_next_store() {
        let start = Instant::now();
        let lyrics = read_lyrics(&json!({ "lyrics": "a" }));
        let mut cache = LyricsCache::default();
        cache.insert(1, lyrics.clone(), start);
        assert_eq!(
            cache.get(1, start + CACHE_TTL - Duration::from_secs(1)),
            Some(lyrics.clone())
        );
        assert_eq!(cache.get(1, start + CACHE_TTL), None);
        cache.insert(2, lyrics, start + CACHE_TTL);
        assert_eq!(cache.0.len(), 1);
    }
}
