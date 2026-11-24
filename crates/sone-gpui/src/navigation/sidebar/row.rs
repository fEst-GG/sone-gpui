use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::Sidebar;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::pages::page::animate_pulse;

pub(super) struct RowLabels {
    title: SharedString,
    subtitle: SharedString,
    is_compact: bool,
}

impl RowLabels {
    pub(super) fn new(title: impl Into<SharedString>, subtitle: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            subtitle: subtitle.into(),
            is_compact: false,
        }
    }

    pub(super) fn compact(mut self) -> Self {
        self.is_compact = true;
        self
    }
}

impl Sidebar {
    pub(super) fn render_row(
        &self,
        id: ElementId,
        thumbnail: AnyElement,
        labels: RowLabels,
        is_active: bool,
        theme: &DerivedTheme,
    ) -> Stateful<Div> {
        let (title_size, subtitle_size, title_leading, subtitle_leading) = if labels.is_compact {
            (13., 11., 16.25, 13.75)
        } else {
            (14., 12., 19.25, 16.5)
        };
        let hover_bg = theme.border_subtle;
        let selector = format!("sidebar-{id}");
        let tooltip_text = labels.title.clone();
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
                                .text_size(px(title_size))
                                .line_height(px(title_leading))
                                .font_weight(TypeRole::TitleSmall.weight())
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(labels.title),
                        )
                        .child(
                            div()
                                .mt(px(2.))
                                .text_size(px(subtitle_size))
                                .line_height(px(subtitle_leading))
                                .font_weight(TypeRole::BodySmall.weight())
                                .text_color(theme.text_faint)
                                .truncate()
                                .child(labels.subtitle),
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
