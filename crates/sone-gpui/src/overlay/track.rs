use sone_services::overlay::OverlayTrack;

use crate::artwork::to_tidal_image_url;
use crate::media_session::build_metadata;
use crate::playback::Player;
use crate::reports::format_stream_quality;

const COVER_SIZE: u32 = 640;

pub(super) fn read_track(player: &Player) -> Option<OverlayTrack> {
    let track = player.current_track().filter(|_| !player.is_stopped())?;
    let metadata = build_metadata(track, false);
    Some(OverlayTrack {
        title: metadata.title,
        artist: metadata.artist,
        album: Some(metadata.album).filter(|album| !album.is_empty()),
        cover_url: track
            .album
            .as_ref()
            .and_then(|album| album.cover.as_deref())
            .and_then(|cover| to_tidal_image_url(cover, COVER_SIZE))
            .map(|url| url.to_string()),
        is_playing: player.is_playing(),
        position_seconds: f64::from(player.position_secs()),
        duration_seconds: f64::from(track.duration),
        quality: player
            .stream_info()
            .map(format_stream_quality)
            .unwrap_or_default(),
    })
}
