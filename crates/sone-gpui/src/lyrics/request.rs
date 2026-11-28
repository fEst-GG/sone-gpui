use std::future::Future;

use gpui_kit::App;
use sone_services::lyrics::{Lyrics, LyricsError, TrackQuery};
use tidal_client::tidal_api::TidalTrack;

use crate::backend::AppState;
use crate::settings::AppSettings;

fn uses_extras(cx: &App) -> bool {
    AppSettings::try_global(cx).is_none_or(|settings| settings.read(cx).get().extra_lyrics_sources)
}

pub fn make_query(track: &TidalTrack) -> TrackQuery {
    let artist = track
        .artist
        .as_ref()
        .or_else(|| track.artists.as_ref().and_then(|artists| artists.first()))
        .map(|artist| artist.name.clone())
        .unwrap_or_default();
    TrackQuery {
        track_id: track.id,
        title: track.title.clone(),
        artist,
        album: track.album.as_ref().map(|album| album.title.clone()),
        duration_secs: track.duration,
        isrc: track.isrc.clone(),
    }
}

pub fn read_cached_lyrics(track_id: u64, cx: &App) -> Option<Lyrics> {
    AppState::global(cx)
        .lyrics
        .read_cached(track_id, uses_extras(cx))
}

pub fn request_lyrics(
    track: &TidalTrack,
    cx: &App,
) -> impl Future<Output = Result<Result<Lyrics, LyricsError>, String>> {
    let state = AppState::global(cx);
    let chain = state.lyrics.clone();
    let (query, uses_extras) = (make_query(track), uses_extras(cx));
    state.spawn(async move { chain.fetch(&query, uses_extras).await })
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tidal_client::tidal_api::TidalTrack;

    use super::make_query;

    fn make_track(extra: serde_json::Value) -> TidalTrack {
        let mut value = json!({"id": 5, "title": "Song", "duration": 200});
        value
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn the_query_takes_the_main_artist_album_duration_and_isrc() {
        let track = make_track(json!({
            "artist": {"id": 1, "name": "Main"},
            "artists": [{"id": 2, "name": "Other"}],
            "album": {"id": 3, "title": "Album"},
            "isrc": "USUG12408493",
        }));
        let query = make_query(&track);
        assert_eq!(
            (query.track_id, query.title.as_str(), query.artist.as_str()),
            (5, "Song", "Main")
        );
        assert_eq!(query.album.as_deref(), Some("Album"));
        assert_eq!(query.duration_secs, 200);
        assert_eq!(query.isrc.as_deref(), Some("USUG12408493"));
    }

    #[test]
    fn without_a_main_artist_the_first_listed_one_is_used() {
        let track = make_track(json!({"artists": [{"id": 2, "name": "Other"}]}));
        assert_eq!(make_query(&track).artist, "Other");
        assert_eq!(make_query(&make_track(json!({}))).artist, "");
    }
}
