use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::track_sort::{SortColumn, TrackSort};
use crate::appearance::{render_tracked_line, DerivedTheme};

pub fn render_sort_label<V: 'static>(
    column: SortColumn,
    label: &'static str,
    sort: Option<TrackSort>,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
    on_sort: impl Fn(&mut V, SortColumn, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let hover_text = theme.accent;
    let icon = match sort.filter(|sort| sort.column == column) {
        Some(sort) if sort.is_ascending => Some("icons/chevron-up.svg"),
        Some(_) => Some("icons/chevron-down.svg"),
        None => None,
    };
    div()
        .id(label)
        .debug_selector(|| format!("sort-{column:?}"))
        .group(label)
        .flex()
        .items_center()
        .gap(px(2.))
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |style| style.text_color(hover_text))
        .child(render_tracked_line(label, 12., 0.1))
        .when_some(icon, |this, icon| {
            this.child(
                svg()
                    .path(icon)
                    .size(px(14.))
                    .text_color(theme.text_muted)
                    .group_hover(label, move |style| style.text_color(hover_text)),
            )
        })
        .on_click(cx.listener(move |this, _, _, cx| on_sort(this, column, cx)))
}

pub fn render_order_label<V: 'static>(
    theme: &DerivedTheme,
    cx: &mut Context<V>,
    on_restore: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let hover_text = theme.accent;
    div()
        .id("sort-order")
        .debug_selector(|| "sort-Order".into())
        .cursor_pointer()
        .hover(move |style| style.text_color(hover_text))
        .child(render_tracked_line("#", 12., 0.1))
        .on_click(cx.listener(move |this, _, _, cx| on_restore(this, cx)))
}
