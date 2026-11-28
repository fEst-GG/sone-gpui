use serde_json::Value;
use sone_core::SoneError;
use sone_services::async_trait;
use sone_services::lyrics::{
    parse_lrc, Lyrics, LyricsError, LyricsProvider, ProviderGroup, TrackQuery,
};
use tidal_client::tidal_api::TidalClient;

pub struct TidalLyricsProvider {
    client: TidalClient,
}

impl TidalLyricsProvider {
    pub fn new(client: TidalClient) -> Self {
        Self { client }
    }
}

#[async_trait]
impl LyricsProvider for TidalLyricsProvider {
    fn name(&self) -> &str {
        "TIDAL"
    }

    fn group(&self) -> ProviderGroup {
        ProviderGroup::Official
    }

    async fn fetch(&self, query: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
        let answer = match self.client.get_track_lyrics(query.track_id).await {
            Ok(answer) => answer,
            Err(SoneError::Api { status: 404, .. }) => return Ok(None),
            Err(error) => return Err(LyricsError(error.to_string())),
        };
        let value = serde_json::to_value(answer).map_err(|error| LyricsError(error.to_string()))?;
        Ok(Some(read_lyrics(&value)))
    }
}

fn read_lyrics(value: &Value) -> Lyrics {
    let read_text = |key: &str| value.get(key).and_then(Value::as_str);
    Lyrics {
        provider: read_text("lyricsProvider").map(str::to_string),
        group: ProviderGroup::Official,
        text: read_text("lyrics").map(str::to_string),
        lines: read_text("subtitles").map(parse_lrc).unwrap_or_default(),
        is_right_to_left: value
            .get("isRightToLeft")
            .and_then(Value::as_bool)
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sone_services::lyrics::{LrcLine, Lyrics, ProviderGroup};

    use super::read_lyrics;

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
                group: ProviderGroup::Official,
                text: Some("one\ntwo".into()),
                lines: vec![LrcLine::new(1., "one")],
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
}
