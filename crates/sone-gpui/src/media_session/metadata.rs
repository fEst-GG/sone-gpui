use sone_services::mpris::TrackMetadata;
use tidal_client::tidal_api::{TidalArtist, TidalTrack};

use crate::artwork::to_tidal_image_url;
use crate::library::format_display_title;

const UNKNOWN_ARTIST: &str = "Unknown Artist";
const ART_SIZE: u32 = 320;
const VIDEO_ART_SIZE: u32 = 640;

fn list_names<'a>(artists: &[&'a TidalArtist]) -> Vec<&'a str> {
    artists.iter().map(|artist| artist.name.as_str()).collect()
}

fn format_artist_credit(track: &TidalTrack) -> String {
    let primary = || {
        let name = track.artist.as_ref().map(|artist| artist.name.as_str());
        name.filter(|name| !name.is_empty())
            .unwrap_or(UNKNOWN_ARTIST)
            .to_string()
    };
    let Some(artists) = track.artists.as_ref().filter(|artists| !artists.is_empty()) else {
        return primary();
    };
    if let [only] = artists.as_slice() {
        return only.name.clone();
    }
    let (main, featured): (Vec<_>, Vec<_>) = artists
        .iter()
        .partition(|artist| artist.artist_type.as_deref() == Some("MAIN"));
    if main.is_empty() {
        return list_names(&featured).join(", ");
    }
    let main_names = list_names(&main).join(", ");
    let featured_names = list_names(&featured);
    match featured_names.split_last() {
        None => main_names,
        Some((last, [])) => format!("{main_names} ft. {last}"),
        Some((last, rest)) => format!("{main_names} ft. {} & {last}", rest.join(", ")),
    }
}

pub(crate) fn build_metadata(track: &TidalTrack, is_favorite: bool) -> TrackMetadata {
    let album = track.album.as_ref();
    let non_empty = |value: Option<&str>| value.filter(|v| !v.is_empty()).map(str::to_string);
    TrackMetadata {
        track_id: track.id,
        title: format_display_title(track),
        artist: format_artist_credit(track),
        album: album.map(|album| album.title.clone()).unwrap_or_default(),
        art_url: album
            .and_then(|album| album.cover.as_deref())
            .and_then(|cover| to_tidal_image_url(cover, ART_SIZE))
            .map(|url| url.to_string())
            .unwrap_or_default(),
        duration_secs: f64::from(track.duration),
        url: Some(format!("tidal://track/{}", track.id)),
        album_artist: non_empty(track.artist.as_ref().map(|artist| artist.name.as_str())),
        track_number: track.track_number,
        disc_number: track.volume_number,
        content_created: non_empty(album.and_then(|album| album.release_date.as_deref())),
        user_rating: Some(if is_favorite { 1. } else { 0. }),
    }
}

pub(crate) fn build_video_metadata(video: &TidalTrack, is_favorite: bool) -> TrackMetadata {
    TrackMetadata {
        track_id: video.id,
        title: video.title.clone(),
        artist: format_artist_credit(video),
        album: String::new(),
        art_url: video
            .image_id
            .as_deref()
            .and_then(|image_id| to_tidal_image_url(image_id, VIDEO_ART_SIZE))
            .map(|url| url.to_string())
            .unwrap_or_default(),
        duration_secs: f64::from(video.duration),
        url: Some(format!("tidal://video/{}", video.id)),
        album_artist: None,
        track_number: None,
        disc_number: None,
        content_created: None,
        user_rating: Some(if is_favorite { 1. } else { 0. }),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{build_metadata, build_video_metadata, format_artist_credit};

    fn make_track(value: serde_json::Value) -> tidal_client::tidal_api::TidalTrack {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn featured_artists_follow_the_main_ones() {
        let track = make_track(json!({
            "id": 1, "title": "S", "duration": 1,
            "artists": [
                { "id": 1, "name": "A", "type": "MAIN" },
                { "id": 2, "name": "B", "type": "MAIN" },
                { "id": 3, "name": "C", "type": "FEATURED" },
                { "id": 4, "name": "D", "type": "FEATURED" },
                { "id": 5, "name": "E", "type": "FEATURED" },
            ],
        }));
        assert_eq!(format_artist_credit(&track), "A, B ft. C, D & E");
    }

    #[test]
    fn untyped_artists_are_comma_separated_and_a_lone_one_stands_alone() {
        let pair = make_track(json!({
            "id": 1, "title": "S", "duration": 1,
            "artists": [{ "id": 1, "name": "A" }, { "id": 2, "name": "B" }],
        }));
        assert_eq!(format_artist_credit(&pair), "A, B");
        let single = make_track(json!({
            "id": 1, "title": "S", "duration": 1,
            "artists": [{ "id": 1, "name": "Solo", "type": "FEATURED" }],
        }));
        assert_eq!(format_artist_credit(&single), "Solo");
        let none = make_track(json!({ "id": 1, "title": "S", "duration": 1 }));
        assert_eq!(format_artist_credit(&none), "Unknown Artist");
    }

    #[test]
    fn metadata_carries_the_fields_the_web_ui_publishes() {
        let track = make_track(json!({
            "id": 42, "title": "Song", "version": "Live", "duration": 200,
            "artist": { "id": 1, "name": "Main" },
            "album": { "id": 9, "title": "Album", "cover": "ab-cd", "releaseDate": "2020-01-02" },
            "trackNumber": 3, "volumeNumber": 2,
        }));
        let metadata = build_metadata(&track, true);
        assert_eq!(metadata.title, "Song (Live)");
        assert_eq!(metadata.artist, "Main");
        assert_eq!(metadata.album, "Album");
        assert_eq!(
            metadata.art_url,
            "https://resources.tidal.com/images/ab/cd/320x320.jpg"
        );
        assert_eq!(metadata.url.as_deref(), Some("tidal://track/42"));
        assert_eq!(metadata.album_artist.as_deref(), Some("Main"));
        assert_eq!(metadata.track_number, Some(3));
        assert_eq!(metadata.disc_number, Some(2));
        assert_eq!(metadata.content_created.as_deref(), Some("2020-01-02"));
        assert_eq!(metadata.user_rating, Some(1.));
        assert_eq!(build_metadata(&track, false).user_rating, Some(0.));
    }

    #[test]
    fn video_metadata_points_at_the_video_and_its_still() {
        let video = make_track(json!({
            "id": 77, "title": "Clip", "duration": 240, "imageId": "aa-bb",
            "artists": [{ "id": 1, "name": "Main", "type": "MAIN" }],
        }));
        let metadata = build_video_metadata(&video, false);
        assert_eq!(
            (
                metadata.title.as_str(),
                metadata.artist.as_str(),
                metadata.album.as_str()
            ),
            ("Clip", "Main", "")
        );
        assert_eq!(
            metadata.art_url,
            "https://resources.tidal.com/images/aa/bb/640x640.jpg"
        );
        assert_eq!(metadata.url.as_deref(), Some("tidal://video/77"));
        assert_eq!(metadata.duration_secs, 240.);
    }
}
