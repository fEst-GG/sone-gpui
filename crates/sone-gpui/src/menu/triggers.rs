use gpui_kit::*;

use super::{MenuAnchor, MenuHost, MenuTarget};
use crate::icon_button::IconButton;

pub fn open_on_right_click(
    target: MenuTarget,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        cx.stop_propagation();
        MenuHost::open(
            target.clone(),
            MenuAnchor::Cursor(event.position),
            window,
            cx,
        );
    }
}

pub fn open_on_click(target: MenuTarget) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        cx.stop_propagation();
        MenuHost::open(
            target.clone(),
            MenuAnchor::Cursor(event.position()),
            window,
            cx,
        );
    }
}

pub fn new_more_button(id: impl Into<ElementId>, target: MenuTarget) -> IconButton {
    IconButton::new(id, "icons/ellipsis.svg")
        .tooltip("More options")
        .on_anchor_click(move |bounds, window, cx| {
            MenuHost::open(target.clone(), MenuAnchor::Button(bounds), window, cx);
        })
}

pub fn render_hover_more_button(
    id: ElementId,
    group: SharedString,
    target: MenuTarget,
) -> IconButton {
    new_more_button(id, target).size(24.).reveal_on_hover(group)
}
