use gpui_kit::*;
use serde::Deserialize;
use serde_json::{json, Value};
use sone_services::mcp::ToolResult;
use tidal_client::tidal_api::TidalTrack;

use super::catalog::TrackArguments;
use super::fail;
use crate::mcp::sanitize::find_artist_name;
use crate::playback::Player;

const DEFAULT_QUEUE_SIZE: usize = 20;
const MAX_QUEUE_SIZE: usize = 50;

fn list_upcoming(player: &Player) -> impl Iterator<Item = &TidalTrack> {
    let entries = player.manual_queue().iter().chain(player.context_queue());
    entries.map(|entry| &entry.track)
}

pub(super) fn describe_now_playing(player: &Player) -> ToolResult {
    let now_playing = player.current_track().map(|track| {
        json!({
            "trackId": track.id,
            "title": track.title,
            "artist": find_artist_name(track),
            "album": track.album.as_ref().map(|album| album.title.clone()),
            "durationSeconds": track.duration,
            "positionSeconds": player.position_secs().max(0.) as u32,
            "isPlaying": player.is_playing(),
        })
    });
    Ok(json!({ "nowPlaying": now_playing }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct QueueArguments {
    limit: Option<usize>,
}

pub(super) fn get_queue(
    arguments: QueueArguments,
    player: &Entity<Player>,
    cx: &mut App,
) -> Task<ToolResult> {
    let limit = arguments
        .limit
        .unwrap_or(DEFAULT_QUEUE_SIZE)
        .min(MAX_QUEUE_SIZE);
    let player = player.read(cx);
    let queue: Vec<Value> = list_upcoming(player)
        .take(limit)
        .map(|track| {
            json!({
                "id": track.id,
                "title": track.title,
                "artist": find_artist_name(track),
            })
        })
        .collect();
    let total = list_upcoming(player).count();
    Task::ready(Ok(json!({ "queue": queue, "total": total })))
}

pub(super) fn clear_queue(player: &mut Player, cx: &mut Context<Player>) -> ToolResult {
    player.clear_queue(cx);
    Ok(json!({ "status": "ok" }))
}

pub(super) fn remove_from_queue(
    arguments: TrackArguments,
    player: &Entity<Player>,
    cx: &mut App,
) -> Task<ToolResult> {
    let track_id = arguments.track_id;
    let result = player.update(cx, |player, cx| {
        let index = list_upcoming(player)
            .position(|track| track.id == track_id)
            .ok_or_else(|| fail(format!("Track {track_id} is not in the queue")))?;
        player.remove_from_queue(index, cx);
        Ok(json!({ "status": "removed" }))
    });
    Task::ready(result)
}
