use gpui_kit::*;
use serde::Deserialize;
use serde_json::json;
use sone_services::mcp::ToolResult;

use super::{describe_error, fail, reject, spawn_request};
use crate::mcp::sanitize::{
    summarize_album, summarize_artist, summarize_found_playlist, summarize_tracks,
};

const DEFAULT_LIMIT: u32 = 10;
const MAX_LIMIT: u32 = 50;
const ALBUM_PAGE_SIZE: u32 = 100;
const MAX_ALBUM_TRACKS: u32 = 200;

fn clamp_limit(limit: Option<u32>) -> u32 {
    limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SearchArguments {
    query: String,
    limit: Option<u32>,
}

pub(super) fn search_tracks(arguments: SearchArguments, cx: &mut App) -> Task<ToolResult> {
    let query = arguments.query.trim().to_string();
    if query.is_empty() {
        return Task::ready(Err(reject("query must not be empty")));
    }
    let limit = clamp_limit(arguments.limit);
    spawn_request(cx, move |client| async move {
        let results = client.search(&query, limit).await.map_err(describe_error)?;
        let albums: Vec<_> = results.albums.iter().map(summarize_album).collect();
        let artists: Vec<_> = results.artists.iter().map(summarize_artist).collect();
        let playlists: Vec<_> = results
            .playlists
            .iter()
            .map(summarize_found_playlist)
            .collect();
        Ok(json!({
            "tracks": summarize_tracks(&results.tracks),
            "albums": albums,
            "artists": artists,
            "playlists": playlists,
        }))
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TrackListArguments {
    track_id: u64,
    limit: Option<u32>,
}

pub(super) fn get_track_radio(arguments: TrackListArguments, cx: &mut App) -> Task<ToolResult> {
    let TrackListArguments { track_id, limit } = arguments;
    let limit = clamp_limit(limit) as usize;
    spawn_request(cx, move |client| async move {
        let track = client.get_track(track_id).await.map_err(describe_error)?;
        let mix_id = track["mixes"]["TRACK_MIX"]
            .as_str()
            .ok_or_else(|| fail(format!("No track radio is available for track {track_id}")))?
            .to_string();
        let mix = client
            .get_mix_items(&mix_id)
            .await
            .map_err(describe_error)?;
        let tracks: Vec<_> = mix.tracks.into_iter().take(limit).collect();
        Ok(json!({ "tracks": summarize_tracks(&tracks) }))
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ArtistArguments {
    artist_id: u64,
    limit: Option<u32>,
}

pub(super) fn get_artist_top_tracks(arguments: ArtistArguments, cx: &mut App) -> Task<ToolResult> {
    let limit = clamp_limit(arguments.limit);
    let artist_id = arguments.artist_id;
    spawn_request(cx, move |client| async move {
        let tracks = client
            .get_artist_top_tracks(artist_id, limit)
            .await
            .map_err(describe_error)?;
        Ok(json!({ "tracks": summarize_tracks(&tracks) }))
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AlbumArguments {
    album_id: u64,
}

pub(super) fn get_album_tracks(arguments: AlbumArguments, cx: &mut App) -> Task<ToolResult> {
    let album_id = arguments.album_id;
    spawn_request(cx, move |client| async move {
        let mut tracks = Vec::new();
        while (tracks.len() as u32) < MAX_ALBUM_TRACKS {
            let offset = tracks.len() as u32;
            let page = client
                .get_album_tracks(album_id, offset, ALBUM_PAGE_SIZE)
                .await
                .map_err(describe_error)?;
            let is_last = page.items.len() < ALBUM_PAGE_SIZE as usize
                || offset + ALBUM_PAGE_SIZE >= page.total_number_of_items;
            tracks.extend(page.items);
            if is_last {
                break;
            }
        }
        Ok(json!({ "tracks": summarize_tracks(&tracks) }))
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TrackArguments {
    pub(super) track_id: u64,
}

pub(super) fn get_track_lyrics(arguments: TrackArguments, cx: &mut App) -> Task<ToolResult> {
    let track_id = arguments.track_id;
    spawn_request(cx, move |client| async move {
        let lyrics = client
            .get_track_lyrics(track_id)
            .await
            .map_err(describe_error)?;
        Ok(json!({
            "lyrics": lyrics.lyrics,
            "subtitles": lyrics.subtitles,
            "isRightToLeft": lyrics.is_right_to_left,
        }))
    })
}
