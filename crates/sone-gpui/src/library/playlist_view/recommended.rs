use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::PlaylistView;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::library::track_list::{render_page_column, ROW_HEIGHT};
use crate::library::track_rows::{
    render_track_header, render_track_row, RowContent, RowPlayback, TrackColumns,
};
use crate::motion::spin;
use crate::pages::detail_header::HeaderMetrics;
use crate::pages::page::page_side_padding;

const ROW_ID_BASE: usize = 1_000_000;
pub(super) const HEADING_HEIGHT: f32 = 83.;
pub(super) const COLUMN_HEADER_HEIGHT: f32 = 49.;
pub(super) const FOOTER_HEIGHT: f32 = 92.;

pub(super) enum RecommendedItem {
    Heading,
    ColumnHeader,
    Row(usize),
    Footer,
}

impl PlaylistView {
    pub(super) fn is_recommended_shown(&self) -> bool {
        !self.tracks.is_empty() && !self.is_loading && !self.recommendations.visible().is_empty()
    }

    pub(super) fn recommended_item_sizes(&self, cx: &App) -> Vec<Pixels> {
        if !self.is_recommended_shown() {
            return Vec::new();
        }
        let column_header_height = match HeaderMetrics::PLAYLIST.resolve(cx).is_stacked() {
            true => 0.,
            false => COLUMN_HEADER_HEIGHT,
        };
        let mut sizes = vec![px(HEADING_HEIGHT), px(column_header_height)];
        sizes.extend(
            self.recommendations
                .visible()
                .iter()
                .map(|_| px(ROW_HEIGHT)),
        );
        sizes.push(px(FOOTER_HEIGHT));
        sizes
    }

    pub(super) fn resolve_recommended_item(&self, offset: usize) -> RecommendedItem {
        let row_count = self.recommendations.visible().len();
        match offset {
            0 => RecommendedItem::Heading,
            1 => RecommendedItem::ColumnHeader,
            offset if offset < row_count + 2 => RecommendedItem::Row(offset - 2),
            _ => RecommendedItem::Footer,
        }
    }

    pub(super) fn render_recommended_item(
        &self,
        item: RecommendedItem,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match item {
            RecommendedItem::Heading => self.render_recommended_heading(theme, cx),
            RecommendedItem::ColumnHeader if HeaderMetrics::PLAYLIST.resolve(cx).is_stacked() => {
                div().into_any_element()
            }
            RecommendedItem::ColumnHeader => render_page_column()
                .px_8()
                .child(
                    render_track_header(TrackColumns::PLAYLIST, theme, cx)
                        .pb(px(10.))
                        .mb(px(9.)),
                )
                .into_any_element(),
            RecommendedItem::Row(row) => self.render_recommended_row(row, theme, cx),
            RecommendedItem::Footer => self.render_refresh_footer(theme, cx),
        }
    }

    fn render_recommended_heading(&self, theme: &DerivedTheme, cx: &App) -> AnyElement {
        render_page_column()
            .px(page_side_padding(cx))
            .pt_10()
            .pb(px(22.))
            .child(
                div()
                    .text_size(px(18.))
                    .line_height(px(21.))
                    .font_weight(TypeRole::TitleMedium.emphasized_weight())
                    .text_color(theme.text_primary)
                    .child("Recommended Tracks"),
            )
            .into_any_element()
    }

    fn render_recommended_row(
        &self,
        row: usize,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(track) = self.recommendations.visible().get(row) else {
            return div().into_any_element();
        };
        let player = self.player.read(cx);
        let is_active = player.current_track().map(|current| current.id) == Some(track.id);
        let playback = RowPlayback {
            player: self.player.clone(),
            is_active,
            is_playing_here: is_active && player.is_playing(),
        };
        let view = cx.entity();
        let added_track = track.clone();
        let on_add = self.is_user_playlist.then(|| {
            Rc::new(move |cx: &mut App| {
                let track = added_track.clone();
                view.update(cx, |this, cx| this.add_recommendation(track, cx));
            }) as _
        });
        let content = RowContent {
            number: Some(row),
            on_add,
            ..RowContent::new(ROW_ID_BASE + row, track)
        };
        render_page_column()
            .px(page_side_padding(cx))
            .child(render_track_row(
                content,
                TrackColumns::PLAYLIST,
                playback,
                theme,
                cx,
                |this, index, _, cx| this.play_recommendation(index - ROW_ID_BASE, cx),
            ))
            .into_any_element()
    }

    fn render_refresh_footer(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> AnyElement {
        let is_loading = self.recommendations.is_loading;
        let hover_background = theme.bg_button_hover;
        let icon = svg()
            .path("icons/refresh-cw.svg")
            .size(px(16.))
            .text_color(theme.text_primary);
        let icon = if is_loading { spin(icon) } else { icon };
        render_page_column()
            .px(page_side_padding(cx))
            .pt_6()
            .pb_8()
            .flex()
            .justify_end()
            .child(
                div()
                    .id("recommendations-refresh")
                    .debug_selector(|| "recommendations-refresh".into())
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_5()
                    .py_2()
                    .rounded_full()
                    .bg(theme.bg_button)
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(TypeRole::LabelLarge.emphasized_weight())
                    .text_color(theme.text_primary)
                    .when(is_loading, |this| this.opacity(0.5))
                    .when(!is_loading, |this| {
                        this.cursor_pointer()
                            .hover(move |style| style.bg(hover_background))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_recommendations(cx);
                            }))
                    })
                    .child(icon)
                    .child("Refresh"),
            )
            .into_any_element()
    }
}
