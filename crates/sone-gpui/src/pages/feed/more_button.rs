use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::FeedView;
use crate::appearance::DerivedTheme;
use crate::menu::{MenuAnchor, MenuHost, MenuTarget};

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
) -> Stateful<Div> {
    let hover_text = theme.text_primary;
    let color = if is_menu_open {
        theme.text_primary
    } else {
        theme.text_muted
    };
    let button_group = SharedString::from(format!("feed-more-{key}"));
    div()
        .id(("feed-more", key))
        .group(button_group.clone())
        .debug_selector(|| format!("feed-more-{key}"))
        .flex_shrink_0()
        .p(px(6.))
        .rounded_full()
        .cursor_pointer()
        .tooltip(|window, cx| Tooltip::new("More options").build(window, cx))
        .when(!is_menu_open, |this| {
            this.invisible().group_hover(group, |style| style.visible())
        })
        .child(
            svg()
                .path("icons/ellipsis.svg")
                .size(px(18.))
                .text_color(color)
                .group_hover(button_group, move |style| style.text_color(hover_text)),
        )
        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            open_row_menu(this, key, target.clone(), event.position(), window, cx);
        }))
}
