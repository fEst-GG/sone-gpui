use gpui_kit::*;

use super::TvShell;
use crate::shortcuts;
use crate::tv::focus::{Direction, TextEdit};
use crate::tv::keys::{resolve_key, MediaCommand, TvKey, SEEK_STEP_SECS};
use crate::tv::media::run_media;
use crate::tv::menu::open_focused_menu;

impl TvShell {
    pub(super) fn handle_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let edit = resolve_text_edit(&event.keystroke);
        let handler = self
            .ring
            .text_handler()
            .filter(|_| !shortcuts::has_overlay(cx));
        if let (Some(edit), Some(handler)) = (edit, handler) {
            if handler(edit, cx) {
                cx.stop_propagation();
                return;
            }
        }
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
                let handler = self.ring.arrow_handler();
                if handler.is_some_and(|handler| handler(direction, window, cx)) {
                    cx.notify();
                    return;
                }
                if self.ring.move_focus(direction) {
                    cx.notify();
                }
            }
            TvKey::Move(direction @ (Direction::Left | Direction::Right))
                if shortcuts::find_topmost_video(cx).is_some() =>
            {
                let step = match direction {
                    Direction::Left => -SEEK_STEP_SECS,
                    _ => SEEK_STEP_SECS,
                };
                run_media(MediaCommand::SeekBy(step), &self.player, window, cx);
            }
            TvKey::Menu if !is_covered && self.prompt.is_none() => {
                if !open_focused_menu(&self.ring, window, cx) && self.is_now_playing_open {
                    self.open_track_menu(window, cx);
                }
            }
            TvKey::Press if is_covered => {
                if let Some(video) = shortcuts::find_topmost_video(cx) {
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
            TvKey::Move(_) | TvKey::Menu | TvKey::HeldRepeat => {}
        }
    }
}

fn resolve_text_edit(keystroke: &Keystroke) -> Option<TextEdit> {
    let modifiers = &keystroke.modifiers;
    if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
        return None;
    }
    if keystroke.key == "backspace" {
        return Some(TextEdit::DeleteBack);
    }
    let text = keystroke.key_char.as_ref()?;
    let mut characters = text.chars();
    let is_printable = match (characters.next(), characters.next()) {
        (Some(character), None) => !character.is_control(),
        _ => false,
    };
    is_printable.then(|| TextEdit::Insert(text.clone()))
}
