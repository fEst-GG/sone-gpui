use gpui_kit::*;
use serde::Deserialize;
use serde_json::json;
use sone_services::mcp::{ToolError, ToolResult};

use super::{fail, reject};
use crate::playback::{Player, Repeat};

const NOTHING_PLAYING_MESSAGE: &str = "Nothing is playing";

fn report_ok() -> ToolResult {
    Ok(json!({ "status": "ok" }))
}

fn require_track(player: &Player) -> Result<(), ToolError> {
    player
        .current_track()
        .map(|_| ())
        .ok_or_else(|| fail(NOTHING_PLAYING_MESSAGE))
}

pub(super) fn pause(player: &mut Player, cx: &mut Context<Player>) -> ToolResult {
    require_track(player)?;
    player.pause(cx);
    report_ok()
}

pub(super) fn resume(player: &mut Player, cx: &mut Context<Player>) -> ToolResult {
    require_track(player)?;
    player.resume(cx);
    report_ok()
}

pub(super) fn skip_next(player: &mut Player, cx: &mut Context<Player>) -> ToolResult {
    require_track(player)?;
    let has_next = !player.manual_queue().is_empty()
        || !player.context_queue().is_empty()
        || player.is_autoplay_enabled()
        || player.repeat() == Repeat::All;
    if !has_next {
        return Err(fail("Nothing to skip to"));
    }
    player.play_next(cx);
    report_ok()
}

pub(super) fn skip_previous(player: &mut Player, cx: &mut Context<Player>) -> ToolResult {
    require_track(player)?;
    player.play_previous(cx);
    report_ok()
}

pub(super) fn toggle_shuffle(player: &mut Player, cx: &mut Context<Player>) -> ToolResult {
    player.toggle_shuffle(cx);
    Ok(json!({ "status": "ok", "shuffle": player.is_shuffled() }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SeekArguments {
    position_seconds: u32,
}

pub(super) fn seek_to(
    arguments: SeekArguments,
    player: &Entity<Player>,
    cx: &mut App,
) -> Task<ToolResult> {
    let result = player.update(cx, |player, cx| {
        let duration_secs = player
            .current_track()
            .map(|track| track.duration)
            .ok_or_else(|| fail(NOTHING_PLAYING_MESSAGE))?;
        let position_secs = arguments.position_seconds.min(duration_secs) as f32;
        player.seek(position_secs, cx);
        match player.position_secs() == position_secs {
            true => Ok(json!({ "status": "seeking" })),
            false => Err(fail("The track is not ready to seek yet")),
        }
    });
    Task::ready(result)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct VolumeArguments {
    level: f32,
}

pub(super) fn set_volume(
    arguments: VolumeArguments,
    player: &Entity<Player>,
    cx: &mut App,
) -> Task<ToolResult> {
    if !(0.0..=1.0).contains(&arguments.level) {
        return Task::ready(Err(reject("level must be between 0.0 and 1.0")));
    }
    player.update(cx, |player, cx| player.set_volume(arguments.level, cx));
    Task::ready(report_ok())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RepeatArguments {
    mode: String,
}

pub(super) fn set_repeat(
    arguments: RepeatArguments,
    player: &Entity<Player>,
    cx: &mut App,
) -> Task<ToolResult> {
    let repeat = match arguments.mode.as_str() {
        "off" => Repeat::Off,
        "all" => Repeat::All,
        "one" => Repeat::One,
        _ => return Task::ready(Err(reject("mode must be \"off\", \"all\", or \"one\""))),
    };
    player.update(cx, |player, cx| player.set_repeat(repeat, cx));
    Task::ready(Ok(json!({ "status": arguments.mode })))
}
