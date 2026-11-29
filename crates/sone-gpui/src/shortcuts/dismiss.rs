use gpui_kit::*;

use crate::maximized_player::MaximizedPlayer;
use crate::menu::MenuHost;
use crate::now_playing::Drawer;
use crate::settings_sheet::SettingsHost;
use crate::shortcuts_modal::ShortcutsModal;
use crate::signal_path::SignalPathPanel;
use crate::video::VideoPlayer;

enum Overlay {
    Drag,
    Shortcuts,
    Settings,
    Menu,
    SignalPath,
    Video(Entity<VideoPlayer>),
    Maximized,
}

fn find_overlay(cx: &App) -> Option<Overlay> {
    if cx.has_active_drag() {
        return Some(Overlay::Drag);
    }
    if ShortcutsModal::global(cx).read(cx).is_open() {
        return Some(Overlay::Shortcuts);
    }
    if SettingsHost::global(cx).read(cx).is_open() {
        return Some(Overlay::Settings);
    }
    if MenuHost::global(cx).read(cx).is_open() {
        return Some(Overlay::Menu);
    }
    if SignalPathPanel::global(cx).read(cx).is_open() {
        return Some(Overlay::SignalPath);
    }
    if let Some(video) = VideoPlayer::try_global(cx).filter(|video| video.read(cx).is_open()) {
        return Some(Overlay::Video(video));
    }
    if MaximizedPlayer::global(cx).read(cx).is_open() {
        return Some(Overlay::Maximized);
    }
    None
}

pub fn has_overlay(cx: &App) -> bool {
    find_overlay(cx).is_some()
}

pub fn find_topmost_video(cx: &App) -> Option<Entity<VideoPlayer>> {
    match find_overlay(cx)? {
        Overlay::Video(video) => Some(video),
        _ => None,
    }
}

pub fn dismiss_overlay(window: &mut Window, cx: &mut App) -> bool {
    let Some(overlay) = find_overlay(cx) else {
        return false;
    };
    match overlay {
        Overlay::Drag => {
            cx.stop_active_drag(window);
        }
        Overlay::Shortcuts => ShortcutsModal::global(cx).update(cx, |modal, cx| modal.dismiss(cx)),
        Overlay::Settings => SettingsHost::global(cx).update(cx, |host, cx| host.close(cx)),
        Overlay::Menu => {}
        Overlay::SignalPath => SignalPathPanel::global(cx).update(cx, |panel, cx| panel.close(cx)),
        Overlay::Video(video) => video.update(cx, |video, cx| match video.is_maximized() {
            true => video.set_maximized(false, cx),
            false => video.close(cx),
        }),
        Overlay::Maximized => {
            MaximizedPlayer::global(cx).update(cx, |state, cx| state.set_open(false, cx))
        }
    }
    true
}

pub fn dismiss_topmost(window: &mut Window, cx: &mut App) {
    if dismiss_overlay(window, cx) {
        return;
    }
    let drawer = Drawer::global(cx);
    if drawer.read(cx).is_open() {
        drawer.update(cx, |drawer, cx| drawer.close(cx));
        return;
    }
    if window.is_fullscreen() {
        window.toggle_fullscreen();
    }
}
