use gpui_kit::*;

use super::FeedView;
use crate::appearance::DerivedTheme;
use crate::icon_button::{IconButton, IconTone};
use crate::menu::{new_more_button, MenuAnchor, MenuHost, MenuTarget};

pub(super) fn open_row_menu(
    view: &mut FeedView,
    key: usize,
    target: MenuTarget,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut Context<FeedView>,
) {
    cx.stop_propagation();
    view.menu_row = Some(key);
    MenuHost::open(target, MenuAnchor::Cursor(position), window, cx);
}

pub(super) fn render_row_more_button(
    key: usize,
    group: SharedString,
    is_menu_open: bool,
    target: MenuTarget,
    theme: &DerivedTheme,
    cx: &mut Context<FeedView>,
) -> IconButton {
    let view = cx.entity();
    let button = new_more_button(("feed-more", key), target.clone())
        .tone(IconTone::Muted)
        .icon_size(18.)
        .size(30.)
        .on_anchor_click(move |bounds, window, cx| {
            view.update(cx, |this, cx| {
                this.menu_row = Some(key);
                cx.notify();
            });
            MenuHost::open(target.clone(), MenuAnchor::Button(bounds), window, cx);
        });
    match is_menu_open {
        true => button.tone(IconTone::Custom(theme.text_primary)),
        false => button.reveal_on_hover(group),
    }
}
