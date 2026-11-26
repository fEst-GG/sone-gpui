use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::page::render_page_container;
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::window_layout::{AdaptiveLayout, LayoutClass};

const REGULAR_COVER_SIZE: f32 = 232.;
const CONTROLS_HEIGHT: f32 = 42.5;

#[derive(Clone, Copy)]
pub struct HeaderMetrics {
    summary_top: f32,
    summary_bottom: f32,
    controls_top: f32,
    controls_bottom: f32,
    label_line_height: Option<f32>,
    title_line_height: f32,
    title_offset: f32,
    text_bottom: f32,
    is_text_clipped: bool,
    cover_size: f32,
    title_size: f32,
    row_bottom: f32,
    is_compact: bool,
}

impl HeaderMetrics {
    pub const PLAYLIST: Self = Self {
        summary_top: 33.,
        summary_bottom: 33.,
        controls_top: 18.,
        controls_bottom: 25.,
        label_line_height: Some(18.),
        title_line_height: 52.5,
        title_offset: -1.,
        text_bottom: 4.,
        is_text_clipped: true,
        ..Self::STANDARD
    };
    pub const LOVED_TRACKS: Self = Self {
        summary_top: 32.,
        summary_bottom: 32.,
        controls_top: 20.,
        controls_bottom: 19.,
        label_line_height: Some(18.),
        title_line_height: 42.,
        title_offset: -1.,
        text_bottom: 2.,
        is_text_clipped: false,
        ..Self::STANDARD
    };
    pub const STANDARD: Self = Self {
        summary_top: 32.,
        summary_bottom: 32.,
        controls_top: 20.,
        controls_bottom: 20.,
        label_line_height: None,
        title_line_height: 52.5,
        title_offset: 0.,
        text_bottom: 4.,
        is_text_clipped: false,
        cover_size: REGULAR_COVER_SIZE,
        title_size: 42.,
        row_bottom: 16.,
        is_compact: false,
    };
    const COMPACT: Self = Self {
        summary_top: 16.,
        summary_bottom: 16.,
        controls_top: 8.,
        controls_bottom: 12.,
        label_line_height: Some(18.),
        title_line_height: 40.,
        title_offset: 0.,
        text_bottom: 2.,
        is_text_clipped: true,
        cover_size: 140.,
        title_size: 32.,
        row_bottom: 8.,
        is_compact: true,
    };

    pub fn resolve(self, cx: &App) -> Self {
        let is_compact = AdaptiveLayout::try_global(cx).is_some_and(|layout| {
            let layout = layout.read(cx);
            let is_desktop = matches!(
                layout.class(),
                LayoutClass::Wide | LayoutClass::Narrow | LayoutClass::Rail
            );
            is_desktop && layout.is_short()
        });
        match is_compact {
            true => Self::COMPACT,
            false => self,
        }
    }

    pub fn measure_height(self, regular_height: f32, footer_height: f32) -> f32 {
        match self.is_compact {
            true => {
                self.summary_top
                    + self.cover_size
                    + self.summary_bottom
                    + self.controls_top
                    + CONTROLS_HEIGHT
                    + self.controls_bottom
                    + footer_height
            }
            false => regular_height,
        }
    }

    pub fn row_bottom(self) -> f32 {
        self.row_bottom
    }

    pub fn scale_to_cover(self, regular_size: f32) -> f32 {
        regular_size * self.cover_size / REGULAR_COVER_SIZE
    }
}

#[derive(IntoElement)]
pub struct DetailHeader {
    theme: DerivedTheme,
    metrics: HeaderMetrics,
    height: Option<f32>,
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
    div()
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
                .text_size(px(metrics.title_size))
                .line_height(px(metrics.title_line_height))
                .font_weight(TypeRole::DisplayMedium.emphasized_weight())
                .text_color(theme.text_primary)
                .text_ellipsis()
                .line_clamp(2)
                .child(title),
        )
}

impl RenderOnce for DetailHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let metrics = self.metrics.resolve(cx);
        let text = render_text(metrics, self.label, self.title, &self.theme).children(self.details);
        let summary = div()
            .px_8()
            .pt(px(metrics.summary_top))
            .pb(px(metrics.summary_bottom))
            .flex()
            .items_end()
            .gap(px(28.))
            .child(
                div()
                    .debug_selector(|| "detail-cover".into())
                    .size(px(metrics.cover_size))
                    .flex_shrink_0()
                    .child(self.cover),
            )
            .child(text);
        let controls = div()
            .px_8()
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
