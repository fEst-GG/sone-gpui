mod metrics;
mod sticky;
#[cfg(test)]
mod tests;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub use self::metrics::HeaderMetrics;
pub use self::sticky::{
    is_column_header_pinned, is_scrolled_under, page_sticky_height, render_collapse_probe,
    ControlSet, StickyHeader, STICKY_ROW_HEIGHT,
};
use super::measure::MeasuredSize;
use super::page::{page_side_padding, render_page_container};
use crate::animation::{Curve, Segment};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::window_layout::AdaptiveLayout;

const HEIGHT_FADE_SEGMENT: Segment = Segment {
    start: 0.,
    end: 0.6,
};
const HEIGHT_FADE_OPACITY: f32 = 0.5;

#[derive(IntoElement)]
pub struct DetailHeader {
    theme: DerivedTheme,
    metrics: HeaderMetrics,
    height: Option<f32>,
    measured_size: Option<MeasuredSize>,
    banner: Option<AnyElement>,
    cover: AnyElement,
    label: &'static str,
    title: SharedString,
    details: Vec<AnyElement>,
    buttons: AnyElement,
    actions: Option<AnyElement>,
    footer: Option<AnyElement>,
}

impl DetailHeader {
    pub fn new(
        cover: AnyElement,
        label: &'static str,
        title: impl Into<SharedString>,
        buttons: AnyElement,
        theme: &DerivedTheme,
    ) -> Self {
        Self {
            theme: *theme,
            metrics: HeaderMetrics::STANDARD,
            height: None,
            measured_size: None,
            banner: None,
            cover,
            label,
            title: title.into(),
            details: Vec::new(),
            buttons,
            actions: None,
            footer: None,
        }
    }

    pub fn metrics(mut self, metrics: HeaderMetrics) -> Self {
        self.metrics = metrics;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    pub fn with_measured_size(mut self, size: MeasuredSize) -> Self {
        self.measured_size = Some(size);
        self
    }

    pub fn banner(mut self, banner: impl IntoElement) -> Self {
        self.banner = Some(banner.into_any_element());
        self
    }

    pub fn details(mut self, details: impl IntoIterator<Item = AnyElement>) -> Self {
        self.details.extend(details);
        self
    }

    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(actions.into_any_element());
        self
    }

    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }
}

fn render_text(
    metrics: HeaderMetrics,
    label: &str,
    title: SharedString,
    theme: &DerivedTheme,
) -> Div {
    let text = div()
        .flex()
        .flex_col()
        .gap_2()
        .pb(px(metrics.text_bottom))
        .min_w_0()
        .when(metrics.is_text_clipped, |this| {
            this.max_h(px(metrics.cover_size)).overflow_hidden()
        })
        .child(
            div()
                .text_size(px(12.))
                .when_some(metrics.label_line_height, |this, height| {
                    this.line_height(px(height))
                })
                .font_weight(TypeRole::LabelMedium.emphasized_weight())
                .text_color(theme.text_secondary)
                .child(render_tracked_text(&label.to_uppercase(), 12., 0.1)),
        )
        .child(
            div()
                .mt(px(metrics.title_offset))
                .debug_selector(|| "detail-title".into())
                .text_size(px(metrics.title_size))
                .line_height(px(metrics.title_line_height))
                .font_weight(TypeRole::DisplayMedium.emphasized_weight())
                .text_color(theme.text_primary)
                .text_ellipsis()
                .line_clamp(2)
                .child(title),
        );
    match metrics.is_stacked {
        true => text.items_center(),
        false => text,
    }
}

impl RenderOnce for DetailHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let metrics = self.metrics.resolve(cx);
        let fade_progress = AdaptiveLayout::try_global(cx)
            .and_then(|layout| layout.read(cx).short_change())
            .and_then(|change| change.compute_progress(HEIGHT_FADE_SEGMENT, Curve::Decelerate, cx));
        if fade_progress.is_some() {
            window.request_animation_frame();
        }
        let side_padding = page_side_padding(cx);
        let text = render_text(metrics, self.label, self.title, &self.theme).children(self.details);
        let summary = div()
            .px(side_padding)
            .pt(px(metrics.summary_top))
            .pb(px(metrics.summary_bottom))
            .flex()
            .map(|this| match metrics.is_stacked {
                true => this.flex_col().items_center().gap(px(14.)),
                false => this.items_end().gap(px(28.)),
            })
            .child(
                div()
                    .debug_selector(|| "detail-cover".into())
                    .size(px(metrics.cover_size))
                    .flex_shrink_0()
                    .child(self.cover),
            )
            .child(text)
            .when_some(fade_progress, |this, progress| {
                this.opacity(HEIGHT_FADE_OPACITY + (1. - HEIGHT_FADE_OPACITY) * progress)
            });
        let controls = div()
            .px(side_padding)
            .pt(px(metrics.controls_top))
            .pb(px(metrics.controls_bottom))
            .flex()
            .items_center()
            .justify_between()
            .child(self.buttons)
            .children(self.actions);
        div()
            .relative()
            .w_full()
            .when_some(self.height, |this, height| this.h(px(height)))
            .children(self.banner)
            .when_some(self.measured_size, |this, size| this.child(size.probe()))
            .child(
                render_page_container()
                    .relative()
                    .when(self.height.is_some(), |this| this.h_full())
                    .child(summary)
                    .child(controls)
                    .children(self.footer),
            )
    }
}
