use gpui_kit::*;
use sone_sync::SyncTrigger;

use super::action::ActionId;
use super::keystroke::parse_keystroke;
use super::Shortcuts;
use crate::collection::{HeartTarget, Library};
use crate::main_window::MainWindow;
use crate::menu::MenuHost;
use crate::playback::Player;
use crate::settings::AppSettings;
use crate::settings_sheet::SettingsHost;
use crate::video::VideoPlayer;

const VOLUME_STEP: f32 = 0.1;

pub fn resolve(
    event: &KeyDownEvent,
    shell_focus: &FocusHandle,
    window: &Window,
    cx: &mut App,
) -> Option<ActionId> {
    let combo = parse_keystroke(&event.keystroke)?;
    let action = Shortcuts::global(cx)
        .read(cx)
        .bindings()
        .find_action(&combo)?;
    if !action.has_target() || (event.is_held && !action.meta().is_repeatable) {
        return None;
    }
    if cx.has_active_drag()
        || MenuHost::global(cx).read(cx).is_open()
        || SettingsHost::global(cx).read(cx).is_open()
    {
        return None;
    }
    let is_modified = combo.has_mod || combo.has_alt;
    if !combo.has_mod && is_typing(window) {
        return None;
    }
    let is_activation_key = combo.code == "Space" && !is_modified;
    if is_activation_key && !shell_focus.is_focused(window) {
        return None;
    }
    Some(action)
}

fn is_typing(window: &Window) -> bool {
    window
        .context_stack()
        .iter()
        .any(|context| context.contains("Input"))
}

pub fn run(action: ActionId, player: &Entity<Player>, window: &mut Window, cx: &mut App) {
    match action {
        ActionId::PlayPause => {
            match VideoPlayer::try_global(cx).filter(|video| video.read(cx).is_open()) {
                Some(video) => video.update(cx, |video, cx| video.toggle_play(cx)),
                None => player.update(cx, |player, cx| player.toggle_play(cx)),
            }
        }
        ActionId::NextTrack => player.update(cx, |player, cx| player.play_next(cx)),
        ActionId::PreviousTrack => player.update(cx, |player, cx| player.play_previous(cx)),
        ActionId::VolumeUp => player.update(cx, |player, cx| player.step_volume(VOLUME_STEP, cx)),
        ActionId::VolumeDown => {
            player.update(cx, |player, cx| player.step_volume(-VOLUME_STEP, cx))
        }
        ActionId::ToggleMute => player.update(cx, |player, cx| player.toggle_mute(cx)),
        ActionId::ToggleLike => {
            let video = VideoPlayer::try_global(cx).and_then(|video| {
                video
                    .read(cx)
                    .session()
                    .map(|session| session.video().clone())
            });
            let target = match video {
                Some(video) => Some(HeartTarget::for_track(&video)),
                None => player.read(cx).current_track().map(HeartTarget::for_track),
            };
            if let Some(target) = target {
                target.toggle(cx);
            }
        }
        ActionId::ToggleShuffle => player.update(cx, |player, cx| player.toggle_shuffle(cx)),
        ActionId::ToggleRepeat => player.update(cx, |player, cx| player.cycle_repeat(cx)),
        ActionId::RefreshData => Library::request_sync(SyncTrigger::Manual, cx),
        ActionId::ToggleExclusive => AppSettings::global(cx).update(cx, |settings, cx| {
            let is_enabled = settings.get().exclusive_mode;
            settings.set_exclusive_mode(!is_enabled, cx);
        }),
        ActionId::ToggleBitPerfect => AppSettings::global(cx).update(cx, |settings, cx| {
            let is_enabled = settings.get().bit_perfect;
            settings.set_bit_perfect(!is_enabled, cx);
        }),
        ActionId::CloseWindow => MainWindow::close(window, cx),
        ActionId::QuitApp => cx.quit(),
        ActionId::FocusSearch
        | ActionId::NavigateBack
        | ActionId::NavigateForward
        | ActionId::ZoomIn
        | ActionId::ZoomOut
        | ActionId::ZoomReset
        | ActionId::ToggleShortcuts
        | ActionId::ToggleLibrary
        | ActionId::WidenLibrary
        | ActionId::NarrowLibrary
        | ActionId::ToggleLibraryFullscreen => {}
    }
}
