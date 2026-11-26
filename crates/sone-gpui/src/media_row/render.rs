use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{render_cover, CoverPlay, RowContent, RowStyle};
use crate::appearance::{new_tooltip, DerivedTheme, TypeRole};
use crate::playback::BLOCKED_OPACITY;

impl RowContent {
    pub(super) fn style_frame(
        &mut self,
        base: Stateful<Div>,
        theme: &DerivedTheme,
    ) -> Stateful<Div> {
        let hover_bg = self.style.hover_background(theme);
        let base = base.group(self.group.clone());
        let base = match self.style {
            RowStyle::Tile => base
                .flex()
                .items_center()
                .min_w_0()
                .h(px(56.))
                .rounded(px(4.))
                .overflow_hidden()
                .bg(theme.bg_inset.alpha(0.4))
                .shadow_sm(),
            RowStyle::List => base.flex().items_center().gap_3().p_2().rounded_md(),
            RowStyle::Sidebar => base
                .w_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(6.))
                .py_2()
                .rounded_md(),
            RowStyle::Compact => base
                .w_full()
                .h(px(32.))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(6.))
                .rounded_md(),
            RowStyle::Mobile => base
                .w_full()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(16.))
                .py(px(8.))
                .rounded_md(),
            RowStyle::Feed => base.flex().items_center().gap_4().p_2().rounded_md(),
            RowStyle::SearchHit => base.flex().items_center().gap_3().p_3(),
            RowStyle::TopHit => base.flex().items_center().gap_4().p_3().rounded_md(),
        };
        let active_bg = self.style.active_background(theme);
        let base = match (self.is_inert, self.is_active, self.style) {
            (true, false, _) => base.cursor_default(),
            (true, true, _) => base.cursor_default().bg(active_bg),
            (false, true, _) => base.cursor_pointer().bg(active_bg),
            (false, false, RowStyle::Tile) => base
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg).shadow_md()),
            (false, false, _) => base.cursor_pointer().hover(move |style| style.bg(hover_bg)),
        };
        let base = match self.selector.take() {
            Some(selector) => base.debug_selector(move || selector),
            None => base,
        };
        base.when(self.is_blocked, |this| this.opacity(BLOCKED_OPACITY))
            .when(self.is_collapsed, |this| this.justify_center())
            .when_some(self.tooltip_text.take(), |this, text| {
                this.tooltip(move |window, cx| new_tooltip(text.clone()).build(window, cx))
            })
    }

    pub(super) fn render_cover(&mut self, theme: &DerivedTheme) -> AnyElement {
        let metrics = self.style.metrics();
        let size = px(metrics.cover_size);
        let frame = div().size(size).flex_shrink_0();
        let frame = match self.style {
            RowStyle::Tile => frame,
            RowStyle::List | RowStyle::SearchHit | RowStyle::TopHit | RowStyle::Mobile => frame
                .rounded(px(4.))
                .overflow_hidden()
                .bg(theme.bg_surface_hover),
            RowStyle::Sidebar | RowStyle::Compact => frame.rounded(px(4.)).overflow_hidden(),
            RowStyle::Feed => frame
                .rounded_md()
                .overflow_hidden()
                .bg(theme.bg_surface_hover)
                .shadow_sm(),
        }
        .when(self.is_cover_round, |this| this.rounded_full())
        .children(self.cover.take());
        let on_play = self.on_play.take().filter(|_| !self.is_collapsed);
        let play = on_play.map(|on_play| CoverPlay {
            id: format!("{}-cover", self.group).into(),
            group: self.group.clone(),
            icon_size: metrics.icon_size,
            scrim: rgba(metrics.scrim),
            on_play,
        });
        render_cover(frame, self.cover_selector.clone(), play)
    }

    pub(super) fn render_labels(&mut self, theme: &DerivedTheme) -> Div {
        let metrics = self.style.metrics();
        let weight = match self.style {
            RowStyle::Tile | RowStyle::Feed => TypeRole::TitleSmall.emphasized_weight(),
            RowStyle::SearchHit | RowStyle::TopHit => TypeRole::BodyMedium.weight(),
            _ => TypeRole::TitleSmall.weight(),
        };
        let title = div()
            .min_w_0()
            .text_size(px(metrics.title_size))
            .when_some(metrics.title_line_height, |this, height| {
                this.line_height(px(height))
            })
            .font_weight(weight)
            .text_color(theme.text_primary)
            .truncate()
            .child(self.title.clone());
        let title = match (self.is_active, self.style) {
            (true, RowStyle::Mobile) => title
                .text_color(theme.accent)
                .font_weight(TypeRole::TitleSmall.emphasized_weight()),
            _ => title,
        };
        let title_line = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .child(title)
            .children(std::mem::take(&mut self.badges));
        let labels = div().flex_1().min_w_0();
        let Some(subtitle) = self.subtitle.take() else {
            return match self.style {
                RowStyle::Tile => labels.flex().items_center().px_3().child(title_line),
                _ => labels.child(title_line),
            };
        };
        let line = div()
            .text_size(px(metrics.subtitle_size))
            .line_height(px(metrics.subtitle_line_height))
            .font_weight(TypeRole::BodySmall.weight())
            .text_color(self.style.subtitle_color(theme));
        let line = match self.marker.take() {
            Some(marker) => line
                .flex()
                .items_center()
                .gap(px(4.))
                .child(marker)
                .child(div().min_w_0().truncate().child(subtitle)),
            None => line.truncate().child(subtitle),
        };
        let line = match self.style {
            RowStyle::Sidebar | RowStyle::Mobile => line.mt(px(2.)),
            _ => line,
        };
        labels.child(title_line).child(line)
    }
}
