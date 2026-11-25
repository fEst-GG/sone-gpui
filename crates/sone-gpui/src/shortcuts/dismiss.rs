use gpui_kit::*;

use crate::maximized_player::MaximizedPlayer;
use crate::menu::MenuHost;
use crate::now_playing::Drawer;
use crate::settings_sheet::SettingsHost;
use crate::shortcuts_modal::ShortcutsModal;
use crate::signal_path::SignalPathPanel;

pub fn dismiss_topmost(window: &mut Window, cx: &mut App) {
    if cx.has_active_drag() {
        cx.stop_active_drag(window);
        return;
    }
    let modal = ShortcutsModal::global(cx);
    if modal.read(cx).is_open() {
        modal.update(cx, |modal, cx| modal.dismiss(cx));
        return;
    }
    let settings = SettingsHost::global(cx);
    if settings.read(cx).is_open() {
        settings.update(cx, |host, cx| host.close(cx));
        return;
    }
    if MenuHost::global(cx).read(cx).is_open() {
        return;
    }
    let signal_path = SignalPathPanel::global(cx);
    if signal_path.read(cx).is_open() {
        signal_path.update(cx, |panel, cx| panel.close(cx));
        return;
    }
    let maximized = MaximizedPlayer::global(cx);
    if maximized.read(cx).is_open() {
        maximized.update(cx, |state, cx| state.set_open(false, cx));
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
