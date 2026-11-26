use crate::appearance::new_tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::LibraryPanel;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::pages::page::animate_pulse;

#[derive(Clone, Copy)]
pub(super) struct CellLayout {
    pub size: f32,
    pub is_labeled: bool,
}

pub(super) struct RowLabels {
    pub(super) title: SharedString,
    pub(super) subtitle: SharedString,
    pub(super) is_pinned: bool,
}

impl RowLabels {
    pub(super) fn new(title: impl Into<SharedString>, subtitle: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            subtitle: subtitle.into(),
            is_pinned: false,
        }
    }

    pub(super) fn with_pin_marker(mut self, is_pinned: bool) -> Self {
        self.is_pinned = is_pinned;
        self
    }
}

impl LibraryPanel {
    pub(super) fn render_row(
        &self,
        id: ElementId,
        thumbnail: AnyElement,
        labels: RowLabels,
        is_active: bool,
        theme: &DerivedTheme,
    ) -> Stateful<Div> {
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
            .when(self.is_collapsed(), |this| this.justify_center())
            .tooltip(move |window, cx| new_tooltip(tooltip_text.clone()).build(window, cx))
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
            .when(!self.is_collapsed(), |this| {
                this.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(19.25))
                                .font_weight(TypeRole::TitleSmall.weight())
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(labels.title),
                        )
                        .child(
                            div()
                                .mt(px(2.))
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_size(px(12.))
                                .line_height(px(16.5))
                                .font_weight(TypeRole::BodySmall.weight())
                                .text_color(theme.text_faint)
                                .when(labels.is_pinned, |this| {
                                    this.child(
                                        svg()
                                            .path("icons/pin.svg")
                                            .size(px(11.))
                                            .flex_shrink_0()
                                            .text_color(theme.accent),
                                    )
                                })
                                .child(div().min_w_0().truncate().child(labels.subtitle)),
                        ),
                )
            })
    }
}

impl LibraryPanel {
    pub(super) fn render_compact_row(
        &self,
        id: ElementId,
        thumbnail: AnyElement,
        title: SharedString,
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
            .h(px(32.))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(6.))
            .rounded_md()
            .cursor_pointer()
            .tooltip(move |window, cx| new_tooltip(tooltip_text.clone()).build(window, cx))
            .map(|this| match is_active {
                true => this.bg(theme.hl_med),
                false => this.hover(move |style| style.bg(hover_bg)),
            })
            .child(
                div()
                    .size(px(24.))
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .child(thumbnail),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.))
                    .line_height(px(18.))
                    .font_weight(TypeRole::TitleSmall.weight())
                    .text_color(theme.text_primary)
                    .truncate()
                    .child(title),
            )
    }

    pub(super) fn render_cell(
        &self,
        id: ElementId,
        thumbnail: AnyElement,
        labels: RowLabels,
        layout: CellLayout,
        is_active: bool,
        theme: &DerivedTheme,
    ) -> Stateful<Div> {
        let hover_bg = theme.border_subtle;
        let selector = format!("sidebar-{id}");
        let (size, tooltip_text) = (layout.size, labels.title.clone());
        div()
            .id(id)
            .debug_selector(|| selector)
            .w(px(size))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(4.))
            .rounded_md()
            .cursor_pointer()
            .tooltip(move |window, cx| new_tooltip(tooltip_text.clone()).build(window, cx))
            .map(|this| match is_active {
                true => this.bg(theme.hl_med),
                false => this.hover(move |style| style.bg(hover_bg)),
            })
            .child(
                div()
                    .size(px(size - 8.))
                    .rounded(px(4.))
                    .overflow_hidden()
                    .child(thumbnail),
            )
            .children(layout.is_labeled.then(|| {
                div()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .font_weight(TypeRole::TitleSmall.weight())
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(labels.title),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(15.))
                            .font_weight(TypeRole::BodySmall.weight())
                            .text_color(theme.text_faint)
                            .truncate()
                            .child(labels.subtitle),
                    )
            }))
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
