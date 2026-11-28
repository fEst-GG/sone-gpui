use gpui_kit::*;
use serde::Deserialize;
use serde_json::json;
use sone_core::{ErrorKind, SoneError};
use sone_services::mcp::{ToolError, ToolResult};
use tidal_client::tidal_api::{TidalClient, TidalTrack};
use tokio::task::JoinSet;

use super::library::find_playlist;
use super::{check_mix_id, check_playlist_uuid, describe_error, fail, fail_internally, reject};
use crate::backend::AppState;
use crate::mcp::sanitize::find_artist_name;
use crate::pages::play::{
    fetch_first_tracks, play_shuffled, play_tracks as start_tracks, MediaTarget,
};
use crate::playback::{PlaybackSource, Player};

const MAX_TRACK_IDS: usize = 50;
const MAX_PARALLEL_REQUESTS: usize = 4;
const NOTHING_STARTED_MESSAGE: &str =
    "Nothing could be played: the tracks are unavailable or blocked by the content settings";

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum PlayAction {
    PlayNow,
    Queue,
    PlayNext,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PlayTracksArguments {
    track_ids: Vec<u64>,
    action: PlayAction,
}

async fn fetch_tracks(client: TidalClient, ids: Vec<u64>) -> Result<Vec<TidalTrack>, ToolError> {
    let mut tracks = Vec::with_capacity(ids.len());
    for chunk in ids.chunks(MAX_PARALLEL_REQUESTS) {
        let mut requests = JoinSet::new();
        for (index, id) in chunk.iter().copied().enumerate() {
            let client = client.clone();
            requests.spawn(async move { (index, id, client.get_track(id).await) });
        }
        let mut chunk_tracks = Vec::with_capacity(chunk.len());
        while let Some(join_result) = requests.join_next().await {
            let (index, id, result) = join_result.map_err(fail_internally)?;
            match result {
                Ok(value) => {
                    let track = serde_json::from_value::<TidalTrack>(value).ok();
                    chunk_tracks.extend(track.map(|track| (index, track)));
                }
                Err(error) if error.kind() == ErrorKind::Rejected => {
                    log::warn!("[mcp] track {id} could not load: {}", error.log_safe())
                }
                Err(error) => return Err(describe_error(error)),
            }
        }
        chunk_tracks.sort_by_key(|(index, _)| *index);
        tracks.extend(chunk_tracks.into_iter().map(|(_, track)| track));
    }
    Ok(tracks)
}

async fn fetch_source(
    client: TidalClient,
    target: MediaTarget,
    unnamed_playlist_uuid: Option<String>,
) -> Result<(Vec<TidalTrack>, Option<String>), SoneError> {
    let tracks = fetch_first_tracks(client.clone(), target).await?;
    let Some(uuid) = unnamed_playlist_uuid else {
        return Ok((tracks, None));
    };
    let details = client.get_playlist_details(&uuid).await.ok();
    let title = details.and_then(|details| details["title"].as_str().map(str::to_string));
    Ok((tracks, title))
}

fn enqueue(player: &Entity<Player>, tracks: Vec<TidalTrack>, is_next: bool, cx: &mut App) -> bool {
    let prefs = player.read(cx).content_prefs();
    if tracks
        .iter()
        .all(|track| prefs.block_reason(track).is_some())
    {
        return false;
    }
    let was_silent = player.read(cx).current_entry_id().is_none();
    player.update(cx, |player, cx| match is_next {
        true => player.insert_next(tracks, cx),
        false => player.add_to_queue(tracks, cx),
    });
    !was_silent || player.read(cx).current_entry_id().is_some()
}

fn start_and_check(player: &Entity<Player>, cx: &mut App, start: impl FnOnce(&mut App)) -> bool {
    let read_entry_id = |cx: &App| player.read(cx).current_entry_id();
    let previous_entry_id = read_entry_id(cx);
    start(cx);
    let current_entry_id = read_entry_id(cx);
    current_entry_id.is_some() && current_entry_id != previous_entry_id
}

pub(super) fn play_tracks(
    arguments: PlayTracksArguments,
    player: &Entity<Player>,
    cx: &mut App,
) -> Task<ToolResult> {
    let PlayTracksArguments { track_ids, action } = arguments;
    if track_ids.is_empty() || track_ids.len() > MAX_TRACK_IDS {
        let message = format!("track_ids must hold 1 to {MAX_TRACK_IDS} IDs");
        return Task::ready(Err(reject(message)));
    }
    let state = AppState::global(cx);
    let request = state.spawn(fetch_tracks(state.tidal_client.clone(), track_ids));
    let player = player.clone();
    cx.spawn(async move |cx| {
        let tracks = request.await.map_err(fail_internally)??;
        let Some(first) = tracks.first() else {
            return Err(fail("None of the tracks could be loaded"));
        };
        let source = PlaybackSource {
            kind: "item".into(),
            id: first.id.to_string(),
            name: first.title.clone(),
        };
        let count = tracks.len();
        let is_started = cx.update(|cx| match action {
            PlayAction::PlayNow => start_and_check(&player, cx, |cx| {
                start_tracks(&player, tracks, None, source, cx)
            }),
            PlayAction::Queue => enqueue(&player, tracks, false, cx),
            PlayAction::PlayNext => enqueue(&player, tracks, true, cx),
        });
        if !is_started {
            return Err(fail(NOTHING_STARTED_MESSAGE));
        }
        let status = match action {
            PlayAction::PlayNow => "play_now",
            PlayAction::Queue => "queue",
            PlayAction::PlayNext => "play_next",
        };
        Ok(json!({ "status": status, "trackCount": count }))
    })
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum SourceType {
    Playlist,
    Album,
    Artist,
    Mix,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SourceArguments {
    source_type: SourceType,
    id: String,
}

fn find_source_name(source_type: SourceType, id: &str, tracks: &[TidalTrack]) -> String {
    let first = tracks.first();
    match source_type {
        SourceType::Album => first
            .and_then(|track| track.album.as_ref())
            .map(|album| album.title.clone())
            .unwrap_or_default(),
        SourceType::Artist => first
            .and_then(|track| track.artists.as_ref())
            .and_then(|artists| artists.iter().find(|artist| artist.id.to_string() == id))
            .map(|artist| artist.name.clone())
            .or_else(|| first.map(find_artist_name))
            .unwrap_or_default(),
        SourceType::Playlist => "Playlist".into(),
        SourceType::Mix => "Mix".into(),
    }
}

fn start_source(
    arguments: SourceArguments,
    is_shuffled: bool,
    player: &Entity<Player>,
    cx: &mut App,
) -> Task<ToolResult> {
    let SourceArguments { source_type, id } = arguments;
    let id = id.trim().to_string();
    let (kind, target) = match source_type {
        SourceType::Playlist => match check_playlist_uuid(&id) {
            Ok(_) => ("playlist", MediaTarget::Playlist(id.clone())),
            Err(error) => return Task::ready(Err(error)),
        },
        SourceType::Mix => match check_mix_id(&id) {
            Ok(_) => ("mix", MediaTarget::Mix(id.clone())),
            Err(error) => return Task::ready(Err(error)),
        },
        SourceType::Album | SourceType::Artist => {
            let Ok(numeric_id) = id.parse::<u64>() else {
                return Task::ready(Err(reject("id must be a numeric TIDAL ID")));
            };
            match source_type {
                SourceType::Album => ("album", MediaTarget::Album(numeric_id)),
                _ => ("artist", MediaTarget::Artist(numeric_id)),
            }
        }
    };
    let library_title = find_playlist(&id, cx).map(|playlist| playlist.title);
    let unnamed_playlist_uuid = (kind == "playlist" && library_title.is_none()).then(|| id.clone());
    let state = AppState::global(cx);
    let request = state.spawn(fetch_source(
        state.tidal_client.clone(),
        target,
        unnamed_playlist_uuid,
    ));
    let player = player.clone();
    cx.spawn(async move |cx| {
        let (tracks, remote_title) = request
            .await
            .map_err(fail_internally)?
            .map_err(describe_error)?;
        if tracks.is_empty() {
            return Err(fail(format!("Nothing to play in {kind} {id}")));
        }
        let name = library_title
            .or(remote_title)
            .unwrap_or_else(|| find_source_name(source_type, &id, &tracks));
        let source = PlaybackSource {
            kind: kind.into(),
            id,
            name,
        };
        let is_started = cx.update(|cx| match is_shuffled {
            true => shuffle_and_start(&player, tracks, source, cx),
            false => start_and_check(&player, cx, |cx| {
                start_tracks(&player, tracks, None, source, cx)
            }),
        });
        if !is_started {
            return Err(fail(NOTHING_STARTED_MESSAGE));
        }
        let status = match is_shuffled {
            true => "shuffling",
            false => "playing",
        };
        Ok(json!({ "status": status }))
    })
}

fn shuffle_and_start(
    player: &Entity<Player>,
    tracks: Vec<TidalTrack>,
    source: PlaybackSource,
    cx: &mut App,
) -> bool {
    let was_shuffled = player.read(cx).is_shuffled();
    if !was_shuffled {
        player.update(cx, |player, cx| player.toggle_shuffle(cx));
    }
    let is_started = start_and_check(player, cx, |cx| play_shuffled(player, tracks, source, cx));
    if !is_started && !was_shuffled {
        player.update(cx, |player, cx| player.toggle_shuffle(cx));
    }
    is_started
}

pub(super) fn play_source(
    arguments: SourceArguments,
    player: &Entity<Player>,
    cx: &mut App,
) -> Task<ToolResult> {
    start_source(arguments, false, player, cx)
}

pub(super) fn shuffle_source(
    arguments: SourceArguments,
    player: &Entity<Player>,
    cx: &mut App,
) -> Task<ToolResult> {
    start_source(arguments, true, player, cx)
}
