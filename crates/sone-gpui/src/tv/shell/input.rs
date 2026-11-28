use gpui_kit::*;

use super::TvShell;
use crate::playback::Player;
use crate::shortcuts::{self, ActionId};
use crate::tv::keys::{resolve_key, MediaCommand, TvKey};
use crate::video::VideoPlayer;

impl TvShell {
    pub(super) fn handle_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = resolve_key(&event.keystroke, event.is_held) else {
            if let Some(action) = shortcuts::resolve(event, &self.focus_handle, window, cx) {
                cx.stop_propagation();
                shortcuts::run(action, &self.player, window, cx);
            }
            return;
        };
        cx.stop_propagation();
        let is_covered = shortcuts::has_overlay(cx);
        match key {
            TvKey::Move(direction) if !is_covered => {
                if self.ring.move_focus(direction) {
                    cx.notify();
                }
            }
            TvKey::Press if is_covered => {
                if let Some(video) =
                    VideoPlayer::try_global(cx).filter(|video| video.read(cx).is_open())
                {
                    video.update(cx, |video, cx| video.toggle_play(cx));
                }
            }
            TvKey::Press => {
                let ring = self.ring.clone();
                window.defer(cx, move |window, cx| {
                    ring.press(window, cx);
                    window.refresh();
                });
            }
            TvKey::Back => self.go_back(window, cx),
            TvKey::Media(command) => run_media(command, &self.player, window, cx),
            TvKey::Move(_) | TvKey::HeldRepeat => {}
        }
    }
}

fn run_media(command: MediaCommand, player: &Entity<Player>, window: &mut Window, cx: &mut App) {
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
