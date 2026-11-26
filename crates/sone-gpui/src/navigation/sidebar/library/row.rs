use crate::appearance::new_tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::media_row::{render_cover, CoverPlay, PlayHandler};
use crate::pages::page::animate_pulse;

#[derive(Clone, Copy)]
pub(super) struct CellLayout {
    pub size: f32,
    pub is_labeled: bool,
}

pub(super) struct RowLabels {
    pub(super) title: SharedString,
    pub(super) subtitle: SharedString,
}

impl RowLabels {
    pub(super) fn new(title: impl Into<SharedString>, subtitle: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            subtitle: subtitle.into(),
        }
    }
}

pub(super) fn render_cell(
    id: ElementId,
    thumbnail: AnyElement,
    labels: RowLabels,
    layout: CellLayout,
    play: Option<PlayHandler>,
    is_active: bool,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let hover_bg = theme.border_subtle;
    let selector = format!("sidebar-{id}");
    let (size, tooltip_text) = (layout.size, labels.title.clone());
    let group = SharedString::from(format!("sidebar-cell-{id:?}"));
    let cover_id = SharedString::from(format!("{group}-cover"));
    let cover_selector = format!("{selector}-cover");
    div()
        .id(id)
        .debug_selector(|| selector)
        .group(group.clone())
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
        .child(render_cover(
            div()
                .size(px(size - 8.))
                .rounded(px(4.))
                .overflow_hidden()
                .child(thumbnail),
            Some(cover_selector),
            play.map(|on_play| CoverPlay {
                id: cover_id.into(),
                group,
                icon_size: 14.,
                scrim: rgba(0x00000066),
                on_play,
            }),
        ))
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
