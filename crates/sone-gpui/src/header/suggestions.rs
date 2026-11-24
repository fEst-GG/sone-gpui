use serde_json::Value;
use tidal_client::tidal_api::TidalTrack;

use crate::pages::json::JsonExt;

#[derive(Debug, Clone, PartialEq)]
pub struct TextSuggestion {
    pub query: String,
    pub is_history: bool,
}

#[derive(Debug, Clone)]
pub enum DirectHit {
    Artist {
        id: u64,
        name: String,
        picture: Value,
    },
    Album {
        id: u64,
        title: String,
        cover: Option<String>,
        artist_name: Option<String>,
        is_ai: bool,
    },
    Track {
        track: Box<TidalTrack>,
        album_id: Option<u64>,
        album_title: String,
    },
    Playlist {
        uuid: String,
        title: String,
        image: Option<String>,
        number_of_tracks: Option<u64>,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Suggestions {
    pub text: Vec<TextSuggestion>,
    pub hits: Vec<DirectHit>,
}

fn read_track(hit: &Value) -> Option<TidalTrack> {
    if let Some(track) = hit.get("track") {
        if let Ok(track) = serde_json::from_value::<TidalTrack>(track.clone()) {
            return Some(track);
        }
    }
    let album = hit.count("albumId").map(|id| {
        serde_json::json!({
            "id": id,
            "title": hit.text("albumTitle").unwrap_or_default(),
            "cover": hit.text("albumCover"),
        })
    });
    let flat = serde_json::json!({
        "id": hit.count("id").unwrap_or(0),
        "title": hit.text("title").unwrap_or_default(),
        "duration": hit.count("duration").unwrap_or(0),
        "artist": hit.text("artistName").map(|name| serde_json::json!({ "id": 0, "name": name })),
        "album": album,
    });
    serde_json::from_value(flat).ok()
}

pub fn read_hit(hit: &Value) -> Option<DirectHit> {
    let read_owned = |key: &str| hit.text(key).map(str::to_string);
    match hit.text("hitType")? {
        "ARTISTS" => Some(DirectHit::Artist {
            id: hit.count("id")?,
            name: read_owned("name").unwrap_or_default(),
            picture: hit.clone(),
        }),
        "ALBUMS" => Some(DirectHit::Album {
            id: hit.count("id")?,
            title: read_owned("title").unwrap_or_default(),
            cover: read_owned("cover"),
            artist_name: read_owned("artistName"),
            is_ai: hit.flag("ai") == Some(true),
        }),
        "TRACKS" => {
            let track = read_track(hit)?;
            Some(DirectHit::Track {
                album_id: hit
                    .count("albumId")
                    .or_else(|| track.album.as_ref().map(|a| a.id)),
                album_title: read_owned("albumTitle")
                    .or_else(|| track.album.as_ref().map(|a| a.title.clone()))
                    .unwrap_or_default(),
                track: Box::new(track),
            })
        }
        "PLAYLISTS" => Some(DirectHit::Playlist {
            uuid: read_owned("uuid")?,
            title: read_owned("title").unwrap_or_default(),
            image: read_owned("image"),
            number_of_tracks: hit.count("numberOfTracks"),
        }),
        _ => None,
    }
}

pub fn parse_suggestions(response: &Value) -> Suggestions {
    Suggestions {
        text: response
            .list("textSuggestions")
            .iter()
            .filter_map(|entry| {
                Some(TextSuggestion {
                    query: entry.text("query")?.to_string(),
                    is_history: entry.text("source") == Some("history"),
                })
            })
            .collect(),
        hits: response
            .list("directHits")
            .iter()
            .filter_map(read_hit)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_suggestions_response_keeps_the_api_order_of_hits() {
        let response = json!({
            "textSuggestions": [
                { "query": "daft", "source": "history" },
                { "query": "daft punk", "source": "suggestion" }
            ],
            "directHits": [
                { "hitType": "ARTISTS", "id": 1, "name": "Daft Punk", "picture": "a-b" },
                { "hitType": "ALBUMS", "id": 2, "title": "Discovery", "cover": "c-d", "artistName": "Daft Punk" },
                { "hitType": "TRACKS", "id": 3, "title": "One More Time", "duration": 320,
                  "artistName": "Daft Punk", "albumId": 2, "albumTitle": "Discovery", "albumCover": "c-d" },
                { "hitType": "PLAYLISTS", "uuid": "u", "title": "Mix", "numberOfTracks": 5 },
                { "hitType": "VIDEOS", "id": 9 }
            ]
        });
        let parsed_suggestions = parse_suggestions(&response);
        assert_eq!(parsed_suggestions.text.len(), 2);
        assert!(parsed_suggestions.text[0].is_history);
        assert!(!parsed_suggestions.text[1].is_history);
        assert_eq!(parsed_suggestions.hits.len(), 4);
        assert!(matches!(
            &parsed_suggestions.hits[0],
            DirectHit::Artist { id: 1, .. }
        ));
        assert!(matches!(
            &parsed_suggestions.hits[1],
            DirectHit::Album { id: 2, .. }
        ));
        match &parsed_suggestions.hits[2] {
            DirectHit::Track {
                track,
                album_id,
                album_title,
            } => {
                assert_eq!(track.title, "One More Time");
                assert_eq!(*album_id, Some(2));
                assert_eq!(album_title, "Discovery");
            }
            other => panic!("expected a track hit, got {other:?}"),
        }
        assert!(matches!(
            &parsed_suggestions.hits[3],
            DirectHit::Playlist {
                number_of_tracks: Some(5),
                ..
            }
        ));
    }

    #[test]
    fn an_empty_response_has_no_rows() {
        let parsed_suggestions = parse_suggestions(&json!({}));
        assert!(parsed_suggestions.text.is_empty() && parsed_suggestions.hits.is_empty());
    }
}
