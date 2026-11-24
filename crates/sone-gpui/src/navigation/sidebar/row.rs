use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::Sidebar;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::pages::page::animate_pulse;

impl Sidebar {
    pub(super) fn render_row(
        &self,
        id: ElementId,
        thumbnail: AnyElement,
        title: SharedString,
        subtitle: SharedString,
        is_active: bool,
        theme: &DerivedTheme,
    ) -> Stateful<Div> {
        let hover_bg = theme.border_subtle;
        let selector = format!("sidebar-{id}");
        let tooltip_text = title.clone();
        div()
            .id(id)
            .debug_selector(|| selector)
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(6.))
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .when(self.is_collapsed, |this| this.justify_center())
            .tooltip(move |window, cx| Tooltip::new(tooltip_text.clone()).build(window, cx))
            .map(|this| {
                if is_active {
                    this.bg(theme.hl_med)
                } else {
                    this.hover(move |style| style.bg(hover_bg))
                }
            })
            .child(
                div()
                    .size(px(40.))
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .child(thumbnail),
            )
            .when(!self.is_collapsed, |this| {
                this.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(16.25))
                                .font_weight(TypeRole::TitleSmall.weight())
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(title),
                        )
                        .child(
                            div()
                                .mt(px(2.))
                                .relative()
                                .top(px(2.))
                                .text_size(px(11.))
                                .line_height(px(13.75))
                                .font_weight(TypeRole::BodySmall.weight())
                                .text_color(theme.text_faint)
                                .truncate()
                                .child(subtitle),
                        ),
                )
            })
    }
}

pub(super) fn render_skeleton_row(index: usize, theme: &DerivedTheme) -> impl IntoElement {
    let bar = |width: DefiniteLength, height: f32| {
        animate_pulse(
            div()
                .h(px(height))
                .w(width)
                .rounded(px(4.))
                .bg(theme.hl_med),
        )
    };
    div()
        .debug_selector(move || format!("sidebar-skeleton-{index}"))
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(6.))
        .py_2()
        .child(animate_pulse(
            div()
                .size(px(40.))
                .flex_shrink_0()
                .rounded(px(4.))
                .bg(theme.hl_med),
        ))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(bar(relative(0.75), 14.))
                .child(bar(relative(0.5), 12.)),
        )
}
