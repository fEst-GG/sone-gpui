use serde_json::{json, Value};
use sone_store::{Favorite, Playlist};
use tidal_client::tidal_api::{TidalAlbumDetail, TidalArtist, TidalPlaylist, TidalTrack};

pub(super) fn find_artist_name(track: &TidalTrack) -> String {
    track
        .artist
        .as_ref()
        .or_else(|| track.artists.as_ref().and_then(|artists| artists.first()))
        .map(|artist| artist.name.clone())
        .unwrap_or_default()
}

pub(super) fn summarize_track(track: &TidalTrack) -> Value {
    json!({
        "id": track.id,
        "title": track.title,
        "artist": find_artist_name(track),
        "album": track.album.as_ref().map(|album| album.title.clone()).unwrap_or_default(),
        "durationSeconds": track.duration,
    })
}

pub(super) fn summarize_tracks(tracks: &[TidalTrack]) -> Vec<Value> {
    tracks.iter().map(summarize_track).collect()
}

pub(super) fn summarize_album(album: &TidalAlbumDetail) -> Value {
    let artist = album
        .artist
        .as_ref()
        .or_else(|| album.artists.as_ref().and_then(|artists| artists.first()))
        .map(|artist| artist.name.clone())
        .unwrap_or_default();
    let release_year = album
        .release_date
        .as_deref()
        .and_then(|date| date.split('-').next())
        .and_then(|year| year.parse::<u16>().ok());
    json!({
        "id": album.id,
        "title": album.title,
        "artist": artist,
        "trackCount": album.number_of_tracks.unwrap_or(0),
        "releaseYear": release_year,
    })
}

pub(super) fn summarize_artist(artist: &TidalArtist) -> Value {
    json!({ "id": artist.id, "name": artist.name })
}

pub(super) fn summarize_found_playlist(playlist: &TidalPlaylist) -> Value {
    json!({
        "uuid": playlist.uuid,
        "title": playlist.title,
        "trackCount": playlist.number_of_tracks.unwrap_or(0),
    })
}

pub(super) fn summarize_playlist(playlist: &Playlist) -> Value {
    json!({
        "uuid": playlist.uuid,
        "title": playlist.title,
        "trackCount": playlist.number_of_tracks.unwrap_or(0),
    })
}

pub(super) fn summarize_favorite<T: serde::de::DeserializeOwned>(
    favorite: &Favorite,
    summarize: impl Fn(&T) -> Value,
) -> Value {
    match serde_json::from_value::<T>(favorite.item.clone()) {
        Ok(item) => summarize(&item),
        Err(_) => json!({ "id": favorite.id.parse::<u64>().ok() }),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sone_store::Favorite;
    use tidal_client::tidal_api::TidalTrack;

    use super::*;

    fn parse_track(value: Value) -> TidalTrack {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_track_keeps_only_public_fields() {
        let track = parse_track(json!({
            "id": 42,
            "title": "Teardrop",
            "duration": 330,
            "artists": [{ "id": 7, "name": "Massive Attack" }],
            "album": { "id": 9, "title": "Mezzanine", "cover": "a-b-c" },
            "url": "http://www.tidal.com/track/42",
            "isrc": "GBAAA9800001",
        }));
        let expectation = json!({
            "id": 42,
            "title": "Teardrop",
            "artist": "Massive Attack",
            "album": "Mezzanine",
            "durationSeconds": 330,
        });
        assert_eq!(summarize_track(&track), expectation);
    }

    #[test]
    fn a_favorite_without_its_item_keeps_the_id() {
        let favorite = Favorite {
            id: "42".into(),
            added_at: "2026-01-01T00:00:00Z".into(),
            item: Value::Null,
        };
        let summary = summarize_favorite(&favorite, summarize_track);
        assert_eq!(summary, json!({ "id": 42 }));
    }

    #[test]
    fn an_album_reports_its_release_year() {
        let album: TidalAlbumDetail = serde_json::from_value(json!({
            "id": 9,
            "title": "Mezzanine",
            "artist": { "id": 7, "name": "Massive Attack" },
            "numberOfTracks": 11,
            "releaseDate": "1998-04-20",
        }))
        .unwrap();
        let expectation = json!({
            "id": 9,
            "title": "Mezzanine",
            "artist": "Massive Attack",
            "trackCount": 11,
            "releaseYear": 1998,
        });
        assert_eq!(summarize_album(&album), expectation);
    }
}
