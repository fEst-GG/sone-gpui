use gpui_kit::*;
use serde_json::Value;
use sone_core::SoneError;
use tidal_client::tidal_api::TidalTrack;

use super::loading::Client;
use crate::backend::AppState;
use crate::library::play_loved_tracks;
use crate::playback::{is_video, PlaybackSource, Player};

pub(crate) const TRACK_PAGE_SIZE: u32 = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum MediaTarget {
    LovedTracks,
    Album(u64),
    Playlist(String),
    Mix(String),
    Artist(u64),
}

pub fn parse_tracks(items: &[Value]) -> Vec<TidalTrack> {
    items
        .iter()
        .filter_map(|item| serde_json::from_value::<TidalTrack>(item.clone()).ok())
        .collect()
}

pub fn play_single(player: &Entity<Player>, track: TidalTrack, cx: &mut App) {
    let source = PlaybackSource {
        kind: "item".into(),
        id: track.id.to_string(),
        name: track.title.clone(),
    };
    player.update(cx, |player, cx| {
        player.play_queue(vec![track], 0, source, cx)
    });
}

pub fn play_tracks(
    player: &Entity<Player>,
    tracks: Vec<TidalTrack>,
    start_id: Option<u64>,
    source: PlaybackSource,
    cx: &mut App,
) {
    let Some(start) = find_start_index(&tracks, start_id) else {
        return;
    };
    player.update(cx, |player, cx| {
        player.play_queue(tracks, start, source, cx)
    });
}

pub fn find_start_index(tracks: &[TidalTrack], start_id: Option<u64>) -> Option<usize> {
    let start = match start_id {
        Some(id) => tracks.iter().position(|track| track.id == id),
        None => tracks.iter().position(|track| !is_video(track)),
    };
    start.filter(|index| !is_video(&tracks[*index]))
}

pub fn play_shuffled(
    player: &Entity<Player>,
    tracks: Vec<TidalTrack>,
    source: PlaybackSource,
    cx: &mut App,
) {
    player.update(cx, |player, cx| player.play_all(tracks, source, true, cx));
}

pub(crate) async fn fetch_first_tracks(
    client: Client,
    target: MediaTarget,
) -> Result<Vec<TidalTrack>, SoneError> {
    match target {
        MediaTarget::Mix(id) => client.get_mix_items(&id).await.map(|mix| mix.tracks),
        MediaTarget::Artist(id) => client.get_artist_top_tracks(id, TRACK_PAGE_SIZE).await,
        target => fetch_track_page(client, target, 0)
            .await
            .map(|page| page.tracks),
    }
}

pub(crate) struct TrackPage {
    pub tracks: Vec<TidalTrack>,
    pub total: u32,
}

pub(crate) async fn fetch_track_page(
    client: Client,
    target: MediaTarget,
    offset: u32,
) -> Result<TrackPage, SoneError> {
    let page = match target {
        MediaTarget::Album(id) => client.get_album_tracks(id, offset, TRACK_PAGE_SIZE).await?,
        MediaTarget::Playlist(uuid) => {
            client
                .get_playlist_tracks_page(&uuid, offset, TRACK_PAGE_SIZE, None, None)
                .await?
        }
        MediaTarget::LovedTracks | MediaTarget::Mix(_) | MediaTarget::Artist(_) => {
            return Ok(TrackPage {
                tracks: Vec::new(),
                total: 0,
            })
        }
    };
    Ok(TrackPage {
        tracks: page.items,
        total: page.total_number_of_items,
    })
}

pub fn play_media(target: MediaTarget, name: String, player: Entity<Player>, cx: &mut App) {
    let (kind, source_id) = match &target {
        MediaTarget::LovedTracks => return play_loved_tracks(player, cx),
        MediaTarget::Album(id) => ("album", id.to_string()),
        MediaTarget::Playlist(uuid) => ("playlist", uuid.clone()),
        MediaTarget::Mix(id) => ("mix", id.clone()),
        MediaTarget::Artist(id) => ("artist", id.to_string()),
    };
    let state = AppState::global(cx);
    let client = state.tidal_client.clone();
    let tracks = state.spawn(fetch_first_tracks(client, target));
    cx.spawn(async move |cx| match tracks.await {
        Ok(Ok(tracks)) => cx.update(|cx| {
            let source = PlaybackSource {
                kind: kind.into(),
                id: source_id,
                name,
            };
            play_tracks(&player, tracks, None, source, cx);
        }),
        Ok(Err(error)) => {
            log::warn!("[play] {source_id} could not start: {}", error.log_safe())
        }
        Err(message) => log::warn!("[play] {source_id} could not start: {message}"),
    })
    .detach();
}
