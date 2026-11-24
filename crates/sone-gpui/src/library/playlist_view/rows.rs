use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::PlaylistView;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::format::{format_date_added, format_duration};
use crate::library::track_list::{
    format_artist_names, format_display_title, render_cell, render_explicit_badge,
    render_page_column, render_skeleton_row, render_track_grid, render_track_number, Column,
    HEADER_HEIGHT, ROW_HEIGHT,
};
use crate::navigation::{format_playlist_count, resolve_creator_name};

impl PlaylistView {
    pub(super) fn render_header(&self, theme: &DerivedTheme) -> AnyElement {
        let creator = (!self.is_user_playlist)
            .then(|| resolve_creator_name(&self.playlist))
            .flatten();
        let track_count = if self.is_loading {
            self.playlist.number_of_tracks
        } else {
            Some(self.tracks.len() as u32)
        };
        render_page_column()
            .h(px(HEADER_HEIGHT))
            .child(
                div()
                    .px_8()
                    .pt_8()
                    .pb_8()
                    .flex()
                    .items_end()
                    .gap(px(28.))
                    .child(
                        div()
                            .size(px(232.))
                            .flex_shrink_0()
                            .rounded_lg()
                            .overflow_hidden()
                            .bg(theme.bg_surface_hover)
                            .shadow_2xl()
                            .child(TidalImage::new(
                                self.playlist
                                    .image
                                    .as_deref()
                                    .and_then(|id| to_tidal_image_url(id, 640)),
                                ImageKind::Playlist,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .pb_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(TypeRole::LabelMedium.emphasized_weight())
                                    .text_color(theme.text_secondary)
                                    .child("PLAYLIST"),
                            )
                            .child(
                                div()
                                    .text_size(px(42.))
                                    .line_height(px(52.5))
                                    .font_weight(TypeRole::DisplayMedium.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .line_clamp(2)
                                    .child(self.playlist.title.clone()),
                            )
                            .when_some(creator, |this, creator| {
                                this.child(
                                    div()
                                        .mt_2()
                                        .text_size(px(14.))
                                        .font_weight(TypeRole::TitleSmall.emphasized_weight())
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(creator),
                                )
                            })
                            .child(
                                div()
                                    .mt_2()
                                    .text_size(px(12.))
                                    .font_weight(TypeRole::LabelMedium.weight())
                                    .text_color(theme.text_muted)
                                    .child(
                                        format_playlist_count(
                                            track_count,
                                            self.playlist.number_of_videos,
                                        )
                                        .to_uppercase(),
                                    ),
                            ),
                    ),
            )
            .child(div().h(px(80.)))
            .into_any_element()
    }

    pub(super) fn render_column_header(&self, theme: &DerivedTheme) -> AnyElement {
        let render_label = |text: &'static str| div().whitespace_nowrap().child(text);
        render_page_column()
            .px_8()
            .child(
                render_track_grid()
                    .py_3()
                    .mb_2()
                    .border_b_1()
                    .border_color(theme.bg_inset)
                    .text_size(px(12.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .text_color(theme.text_muted)
                    .child(render_cell(Column::Number).child(render_label("#")))
                    .child(render_cell(Column::Title).child(render_label("TITLE")))
                    .child(render_cell(Column::Artist).child(render_label("ARTIST")))
                    .child(render_cell(Column::Album).child(render_label("ALBUM")))
                    .when(self.is_user_playlist, |this| {
                        this.child(render_cell(Column::DateAdded).child(render_label("DATE ADDED")))
                    })
                    .child(render_cell(Column::Duration).child(render_label("TIME")))
                    .child(render_cell(Column::Actions)),
            )
            .into_any_element()
    }

    pub(super) fn render_track_row(
        &self,
        index: usize,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(track) = self.tracks.get(index) else {
            return render_page_column()
                .px_8()
                .child(render_skeleton_row(self.is_user_playlist, theme))
                .into_any_element();
        };
        let player = self.player.read(cx);
        let is_active = player.current_track().map(|t| t.id) == Some(track.id);
        let is_playing_here = is_active && player.is_playing();
        let hover_bg = theme.hl_faint;
        let group = SharedString::from(format!("track-row-{index}"));
        let title_color = if is_active {
            theme.accent
        } else {
            theme.text_primary
        };
        render_page_column()
            .px_8()
            .child(
                render_track_grid()
                    .id(("track-row", index))
                    .debug_selector(|| format!("track-row-{index}"))
                    .group(group.clone())
                    .h(px(ROW_HEIGHT))
                    .rounded_md()
                    .cursor_pointer()
                    .when(is_active, |this| this.bg(hover_bg))
                    .hover(move |style| style.bg(hover_bg))
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        if event.click_count() == 2 {
                            this.play_from(index, cx);
                        }
                    }))
                    .child(render_cell(Column::Number).child(render_track_number(
                        index,
                        is_active,
                        is_playing_here,
                        group.clone(),
                        theme,
                    )))
                    .child(
                        render_cell(Column::Title)
                            .gap_3()
                            .child(
                                div()
                                    .size(px(40.))
                                    .flex_shrink_0()
                                    .rounded(px(4.))
                                    .overflow_hidden()
                                    .bg(theme.bg_surface_hover)
                                    .child(TidalImage::new(
                                        track
                                            .album
                                            .as_ref()
                                            .and_then(|album| album.cover.as_deref())
                                            .and_then(|id| to_tidal_image_url(id, 160)),
                                        ImageKind::Album,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .line_height(px(20.6))
                                            .font_weight(if is_active {
                                                TypeRole::TitleSmall.emphasized_weight()
                                            } else {
                                                TypeRole::TitleSmall.weight()
                                            })
                                            .text_color(title_color)
                                            .truncate()
                                            .child(format_display_title(track)),
                                    )
                                    .when(track.explicit == Some(true), |this| {
                                        this.child(render_explicit_badge(theme))
                                    }),
                            ),
                    )
                    .child(
                        render_cell(Column::Artist).child(
                            div()
                                .text_size(px(14.))
                                .font_weight(TypeRole::BodyMedium.weight())
                                .text_color(theme.text_muted)
                                .truncate()
                                .child(format_artist_names(track)),
                        ),
                    )
                    .child(
                        render_cell(Column::Album).child(
                            div()
                                .text_size(px(14.))
                                .font_weight(TypeRole::BodyMedium.weight())
                                .text_color(theme.text_muted)
                                .truncate()
                                .child(
                                    track
                                        .album
                                        .as_ref()
                                        .map(|album| album.title.clone())
                                        .unwrap_or_default(),
                                ),
                        ),
                    )
                    .when(self.is_user_playlist, |this| {
                        this.child(
                            render_cell(Column::DateAdded).child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(TypeRole::BodyMedium.weight())
                                    .text_color(theme.text_muted)
                                    .truncate()
                                    .child(
                                        track
                                            .date_added
                                            .as_deref()
                                            .map(format_date_added)
                                            .unwrap_or_default(),
                                    ),
                            ),
                        )
                    })
                    .child(
                        render_cell(Column::Duration)
                            .text_size(px(14.))
                            .font_weight(TypeRole::BodyMedium.weight())
                            .text_color(theme.text_muted)
                            .child(format_duration(track.duration)),
                    )
                    .child(render_cell(Column::Actions)),
            )
            .into_any_element()
    }
}
