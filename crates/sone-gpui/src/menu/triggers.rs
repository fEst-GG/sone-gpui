use gpui_kit::*;

use super::{AnchorButton, MenuAnchor, MenuHost, MenuTarget};
use crate::appearance::DerivedTheme;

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

pub fn render_hover_more_button(
    id: ElementId,
    group: SharedString,
    target: MenuTarget,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    AnchorButton {
        id,
        icon: "icons/ellipsis.svg",
        icon_size: 16.,
        padding: 4.,
        tooltip: Some("More options"),
        color: theme.text_faint,
    }
    .render(theme, move |bounds, window, cx| {
        MenuHost::open(target.clone(), MenuAnchor::Button(bounds), window, cx);
    })
    .flex_shrink_0()
    .invisible()
    .group_hover(group, |style| style.visible())
}
