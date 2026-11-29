use gpui_kit::Keystroke;

use super::focus::Direction;

pub const SEEK_STEP_SECS: f32 = 10.;
pub const VOLUME_STEP: f32 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TvKey {
    Move(Direction),
    Press,
    Back,
    Menu,
    Media(MediaCommand),
    HeldRepeat,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaCommand {
    TogglePlay,
    Pause,
    Next,
    Previous,
    SeekBy(f32),
    VolumeBy(f32),
    ToggleMute,
}

impl MediaCommand {
    fn is_repeatable(self) -> bool {
        matches!(self, MediaCommand::SeekBy(_) | MediaCommand::VolumeBy(_))
    }
}

pub fn resolve_key(keystroke: &Keystroke, is_held: bool) -> Option<TvKey> {
    let modifiers = &keystroke.modifiers;
    if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
        return None;
    }
    let key = match keystroke.key.as_str() {
        "up" => TvKey::Move(Direction::Up),
        "down" => TvKey::Move(Direction::Down),
        "left" => TvKey::Move(Direction::Left),
        "right" => TvKey::Move(Direction::Right),
        "enter" => TvKey::Press,
        "escape" | "backspace" | "back" => TvKey::Back,
        "menu" => TvKey::Menu,
        name => TvKey::Media(resolve_media_key(name)?),
    };
    let is_repeatable = match key {
        TvKey::Move(_) => true,
        TvKey::Media(command) => command.is_repeatable(),
        _ => false,
    };
    Some(if is_held && !is_repeatable {
        TvKey::HeldRepeat
    } else {
        key
    })
}

fn resolve_media_key(name: &str) -> Option<MediaCommand> {
    Some(match name {
        "xf86audioplay" => MediaCommand::TogglePlay,
        "xf86audiopause" | "xf86audiostop" => MediaCommand::Pause,
        "xf86audionext" => MediaCommand::Next,
        "xf86audioprev" => MediaCommand::Previous,
        "xf86audioforward" => MediaCommand::SeekBy(SEEK_STEP_SECS),
        "xf86audiorewind" => MediaCommand::SeekBy(-SEEK_STEP_SECS),
        "xf86audioraisevolume" => MediaCommand::VolumeBy(VOLUME_STEP),
        "xf86audiolowervolume" => MediaCommand::VolumeBy(-VOLUME_STEP),
        "xf86audiomute" => MediaCommand::ToggleMute,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use gpui_kit::Keystroke;

    use super::{resolve_key, Direction, MediaCommand, TvKey, SEEK_STEP_SECS};

    fn resolve(text: &'static str, is_held: bool) -> Option<TvKey> {
        resolve_key(&Keystroke::parse(text).unwrap(), is_held)
    }

    #[test]
    fn remote_keys_map_to_tv_keys() {
        let cases = [
            ("up", Some(TvKey::Move(Direction::Up))),
            ("left", Some(TvKey::Move(Direction::Left))),
            ("enter", Some(TvKey::Press)),
            ("escape", Some(TvKey::Back)),
            ("backspace", Some(TvKey::Back)),
            ("back", Some(TvKey::Back)),
            ("menu", Some(TvKey::Menu)),
            ("shift-down", Some(TvKey::Move(Direction::Down))),
            (
                "xf86audioplay",
                Some(TvKey::Media(MediaCommand::TogglePlay)),
            ),
            ("xf86audiostop", Some(TvKey::Media(MediaCommand::Pause))),
            ("xf86audionext", Some(TvKey::Media(MediaCommand::Next))),
            (
                "xf86audiorewind",
                Some(TvKey::Media(MediaCommand::SeekBy(-SEEK_STEP_SECS))),
            ),
            ("ctrl-left", None),
            ("alt-enter", None),
            ("space", None),
            ("a", None),
        ];
        for (text, expected) in cases {
            assert_eq!(resolve(text, false), expected, "{text}");
        }
    }

    #[test]
    fn a_held_key_repeats_only_moves_seeks_and_volume_steps() {
        let cases = [
            ("right", TvKey::Move(Direction::Right)),
            (
                "xf86audioforward",
                TvKey::Media(MediaCommand::SeekBy(SEEK_STEP_SECS)),
            ),
            ("enter", TvKey::HeldRepeat),
            ("escape", TvKey::HeldRepeat),
            ("menu", TvKey::HeldRepeat),
            ("xf86audioplay", TvKey::HeldRepeat),
            ("xf86audionext", TvKey::HeldRepeat),
        ];
        for (text, expected) in cases {
            assert_eq!(resolve(text, true), Some(expected), "{text}");
        }
    }
}
