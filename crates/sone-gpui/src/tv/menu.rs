use gpui_kit::*;

use super::focus::FocusRing;
use crate::menu::{MenuAnchor, MenuHost};

pub fn open_focused_menu(ring: &FocusRing, window: &mut Window, cx: &mut App) -> bool {
    let Some((target, bounds)) = ring.current_menu() else {
        return false;
    };
    MenuHost::open(target, MenuAnchor::Button(bounds), window, cx);
    true
}
