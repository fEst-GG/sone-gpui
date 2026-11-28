mod catalog;
mod controls;
mod favorite_edits;
mod library;
mod playback;
mod playlist_edits;
mod queue;

use std::future::Future;

use gpui_kit::*;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;
use sone_core::{ErrorKind, SoneError};
use sone_services::mcp::{ToolError, ToolResult};
use tidal_client::tidal_api::TidalClient;

use crate::backend::AppState;
use crate::playback::Player;

const SIGNED_OUT_MESSAGE: &str = "SONE is not signed in to TIDAL";
const INTERNAL_MESSAGE: &str = "SONE could not complete the request";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArguments {}

fn reject(message: impl Into<String>) -> ToolError {
    ToolError::InvalidArguments(message.into())
}

fn fail(message: impl Into<String>) -> ToolError {
    ToolError::Failure(message.into())
}

fn describe_error(error: SoneError) -> ToolError {
    let message = match (&error, error.kind()) {
        (SoneError::InvalidId, _) => "The TIDAL id is not valid",
        (
            SoneError::Api {
                status: 404 | 410, ..
            },
            _,
        ) => "TIDAL has no such item",
        (
            SoneError::Api {
                status: 401 | 403, ..
            },
            ErrorKind::Rejected,
        ) => "TIDAL does not allow this request",
        (SoneError::Api { status, .. }, ErrorKind::Rejected) => {
            return fail(format!("TIDAL refused the request (status {status})"));
        }
        (_, ErrorKind::SessionExpired) => "Your TIDAL session expired. Sign in to SONE again.",
        (_, ErrorKind::Network) => "Unable to reach TIDAL",
        (_, ErrorKind::RateLimited) => "TIDAL is limiting requests; try again in a moment",
        (_, ErrorKind::Server) => "TIDAL had a server error",
        (_, ErrorKind::Rejected) => "TIDAL refused the request",
        (_, ErrorKind::Conflict) => "The playlist was changed elsewhere; try again",
        (_, ErrorKind::Interrupted) => "The request to TIDAL was interrupted",
        (_, ErrorKind::Internal) => INTERNAL_MESSAGE,
    };
    fail(message)
}

fn fail_internally<E>(_: E) -> ToolError {
    fail(INTERNAL_MESSAGE)
}

fn check_playlist_uuid(uuid: &str) -> Result<&str, ToolError> {
    let is_uuid = uuid.len() == 36
        && uuid.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        });
    match is_uuid {
        true => Ok(uuid),
        false => Err(reject("playlist_uuid must be a TIDAL playlist UUID")),
    }
}

fn check_mix_id(id: &str) -> Result<&str, ToolError> {
    let is_mix_id = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_hexdigit());
    match is_mix_id {
        true => Ok(id),
        false => Err(reject("id must be a TIDAL mix ID")),
    }
}

fn run_with_arguments<T: DeserializeOwned>(
    arguments: Value,
    cx: &mut App,
    run: impl FnOnce(T, &mut App) -> Task<ToolResult>,
) -> Task<ToolResult> {
    match serde_json::from_value::<T>(arguments) {
        Ok(arguments) => run(arguments, cx),
        Err(error) => Task::ready(Err(reject(error.to_string()))),
    }
}

fn run_with_player<T: DeserializeOwned>(
    arguments: Value,
    player: &Entity<Player>,
    cx: &mut App,
    run: impl FnOnce(T, &Entity<Player>, &mut App) -> Task<ToolResult>,
) -> Task<ToolResult> {
    let player = player.clone();
    run_with_arguments(arguments, cx, move |arguments, cx| {
        run(arguments, &player, cx)
    })
}

fn read_player(
    arguments: Value,
    player: &Entity<Player>,
    cx: &mut App,
    read: impl FnOnce(&Player) -> ToolResult,
) -> Task<ToolResult> {
    let result = serde_json::from_value::<NoArguments>(arguments)
        .map_err(|error| reject(error.to_string()))
        .and_then(|_| read(player.read(cx)));
    Task::ready(result)
}

fn control_player(
    arguments: Value,
    player: &Entity<Player>,
    cx: &mut App,
    control: impl FnOnce(&mut Player, &mut Context<Player>) -> ToolResult,
) -> Task<ToolResult> {
    let result = match serde_json::from_value::<NoArguments>(arguments) {
        Ok(_) => player.update(cx, control),
        Err(error) => Err(reject(error.to_string())),
    };
    Task::ready(result)
}

fn require_user_id(cx: &App) -> Result<u64, ToolError> {
    AppState::global(cx)
        .tidal_client
        .user_id()
        .ok_or_else(|| fail(SIGNED_OUT_MESSAGE))
}

fn spawn_request<F>(cx: &App, make_request: impl FnOnce(TidalClient) -> F) -> Task<ToolResult>
where
    F: Future<Output = ToolResult> + Send + 'static,
{
    let state = AppState::global(cx);
    let request = state.spawn(make_request(state.tidal_client.clone()));
    cx.spawn(async move |_| request.await.map_err(fail_internally)?)
}

pub(super) fn run_tool(
    name: &str,
    arguments: Value,
    player: &Entity<Player>,
    cx: &mut App,
) -> Task<ToolResult> {
    match name {
        "search_tracks" => run_with_arguments(arguments, cx, catalog::search_tracks),
        "get_track_radio" => run_with_arguments(arguments, cx, catalog::get_track_radio),
        "get_artist_top_tracks" => {
            run_with_arguments(arguments, cx, catalog::get_artist_top_tracks)
        }
        "get_album_tracks" => run_with_arguments(arguments, cx, catalog::get_album_tracks),
        "get_track_lyrics" => run_with_arguments(arguments, cx, catalog::get_track_lyrics),
        "get_favorite_tracks" => run_with_arguments(arguments, cx, library::get_favorite_tracks),
        "get_favorite_albums" => run_with_arguments(arguments, cx, library::get_favorite_albums),
        "get_favorite_artists" => run_with_arguments(arguments, cx, library::get_favorite_artists),
        "is_track_favorited" => run_with_arguments(arguments, cx, library::is_track_favorited),
        "get_user_playlists" => run_with_arguments(arguments, cx, library::get_user_playlists),
        "get_playlist_tracks" => run_with_arguments(arguments, cx, library::get_playlist_tracks),
        "favorite_track" => run_with_arguments(arguments, cx, favorite_edits::favorite_track),
        "favorite_album" => run_with_arguments(arguments, cx, favorite_edits::favorite_album),
        "favorite_artist" => run_with_arguments(arguments, cx, favorite_edits::favorite_artist),
        "create_playlist" => run_with_arguments(arguments, cx, playlist_edits::create_playlist),
        "update_playlist" => run_with_arguments(arguments, cx, playlist_edits::update_playlist),
        "delete_playlist" => run_with_arguments(arguments, cx, playlist_edits::delete_playlist),
        "add_to_playlist" => run_with_arguments(arguments, cx, playlist_edits::add_to_playlist),
        "remove_track_from_playlist" => {
            run_with_arguments(arguments, cx, playlist_edits::remove_track_from_playlist)
        }
        "get_now_playing" => read_player(arguments, player, cx, queue::describe_now_playing),
        "get_queue" => run_with_player(arguments, player, cx, queue::get_queue),
        "play_tracks" => run_with_player(arguments, player, cx, playback::play_tracks),
        "play_source" => run_with_player(arguments, player, cx, playback::play_source),
        "shuffle_source" => run_with_player(arguments, player, cx, playback::shuffle_source),
        "pause" => control_player(arguments, player, cx, controls::pause),
        "resume" => control_player(arguments, player, cx, controls::resume),
        "skip_next" => control_player(arguments, player, cx, controls::skip_next),
        "skip_previous" => control_player(arguments, player, cx, controls::skip_previous),
        "clear_queue" => control_player(arguments, player, cx, queue::clear_queue),
        "toggle_shuffle" => control_player(arguments, player, cx, controls::toggle_shuffle),
        "seek_to" => run_with_player(arguments, player, cx, controls::seek_to),
        "set_volume" => run_with_player(arguments, player, cx, controls::set_volume),
        "remove_from_queue" => run_with_player(arguments, player, cx, queue::remove_from_queue),
        "set_repeat" => run_with_player(arguments, player, cx, controls::set_repeat),
        _ => Task::ready(Err(reject(format!("Unknown tool: {name}")))),
    }
}
