use gpui_kit::*;

use super::keys::MediaCommand;
use crate::playback::Player;
use crate::shortcuts::{self, ActionId};
use crate::video::VideoPlayer;

pub fn run_media(
    command: MediaCommand,
    player: &Entity<Player>,
    window: &mut Window,
    cx: &mut App,
) {
    let video = VideoPlayer::try_global(cx).filter(|video| video.read(cx).is_open());
    match command {
        MediaCommand::TogglePlay => shortcuts::run(ActionId::PlayPause, player, window, cx),
        MediaCommand::Next => shortcuts::run(ActionId::NextTrack, player, window, cx),
        MediaCommand::Previous => shortcuts::run(ActionId::PreviousTrack, player, window, cx),
        MediaCommand::ToggleMute => shortcuts::run(ActionId::ToggleMute, player, window, cx),
        MediaCommand::VolumeBy(step) => {
            player.update(cx, |player, cx| player.step_volume(step, cx))
        }
        MediaCommand::Pause => match video {
            Some(video) => video.update(cx, |video, cx| video.pause(cx)),
            None => player.update(cx, |player, cx| player.pause(cx)),
        },
        MediaCommand::SeekBy(step) => match video {
            Some(video) => video.update(cx, |video, cx| {
                let session = video
                    .session()
                    .map(|session| (session.position_secs(), session.duration_secs()));
                if let Some(position) = session
                    .and_then(|(position, duration)| shift_position(position, step, duration))
                {
                    video.seek(position, cx);
                }
            }),
            None => player.update(cx, |player, cx| {
                let duration = player
                    .current_track()
                    .map_or(0., |track| track.duration as f32);
                if let Some(position) = shift_position(player.position_secs(), step, duration) {
                    player.seek(position, cx);
                }
            }),
        },
    }
}

fn shift_position(position_secs: f32, step_secs: f32, duration_secs: f32) -> Option<f32> {
    (duration_secs > 0.)
        .then(|| (position_secs + step_secs).clamp(0., (duration_secs - 1.).max(0.)))
}
