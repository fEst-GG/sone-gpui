use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::PlaylistView;
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};
use crate::library::sort_label::render_sort_label;
use crate::library::track_list::{
    render_cell, render_page_column, render_skeleton_row, render_track_grid, Column,
};
use crate::library::track_rows::{render_track_row, RowContent, RowPlayback, TrackColumns};
use crate::library::track_sort::SortColumn;
use crate::pages::page::page_side_padding;
use crate::window_layout::AdaptiveLayout;

impl PlaylistView {
    pub(super) fn render_column_header(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if AdaptiveLayout::uses_mobile_shell(cx) {
            return div().into_any_element();
        }
        let columns = TrackColumns {
            has_date_added: self.is_user_playlist,
            ..TrackColumns::PLAYLIST
        }
        .fit_to_layout(cx);
        let mut render_sort = |column, label| {
            render_sort_label(
                column,
                label,
                self.sort,
                theme,
                cx,
                |this: &mut Self, column, cx| this.sort_by(column, cx),
            )
        };
        let title = render_sort(SortColumn::Name, "TITLE");
        let artist = render_sort(SortColumn::Artist, "ARTIST");
        let album = render_sort(SortColumn::Album, "ALBUM");
        let duration = render_sort(SortColumn::Length, "TIME");
        render_page_column()
            .px_8()
            .child(
                render_track_grid()
                    .pt(px(14.))
                    .pb_2p5()
                    .mb(px(12.))
                    .border_b_1()
                    .border_color(theme.bg_inset)
                    .text_size(px(12.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .text_color(theme.text_muted)
                    .child(
                        render_cell(Column::Number).child(
                            div()
                                .whitespace_nowrap()
                                .child(render_tracked_line("#", 12., 0.1)),
                        ),
                    )
                    .child(render_cell(Column::Title).child(title))
                    .when(columns.has_artist, |this| {
                        this.child(render_cell(Column::Artist).child(artist))
                    })
                    .when(columns.has_album, |this| {
                        this.child(render_cell(Column::Album).child(album))
                    })
                    .when(columns.has_date_added, |this| {
                        this.child(
                            render_cell(Column::DateAdded)
                                .child(render_sort(SortColumn::Date, "DATE ADDED")),
                        )
                    })
                    .when(columns.has_duration, |this| {
                        this.child(render_cell(Column::Duration).child(duration))
                    })
                    .child(render_cell(Column::Actions)),
            )
            .into_any_element()
    }

    pub(super) fn render_filter(&self, cx: &App) -> AnyElement {
        render_page_column()
            .px(page_side_padding(cx))
            .pb(px(15.))
            .child(self.filter.clone())
            .into_any_element()
    }

    pub(super) fn render_row(
        &self,
        row: usize,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let index = self.resolve_position(row);
        let Some(track) = self.tracks.get(index) else {
            return render_page_column()
                .px(page_side_padding(cx))
                .child(render_skeleton_row(self.is_user_playlist, theme, cx))
                .into_any_element();
        };
        let player = self.player.read(cx);
        let is_active = player.current_track().map(|current| current.id) == Some(track.id);
        let playback = RowPlayback {
            player: self.player.clone(),
            is_active,
            is_playing_here: is_active && player.is_playing(),
        };
        let columns = TrackColumns {
            has_date_added: self.is_user_playlist,
            ..TrackColumns::PLAYLIST
        };
        let content = RowContent {
            target: self.build_menu_target(index, track),
            ..RowContent::new(index, track)
        };
        render_page_column()
            .px(page_side_padding(cx))
            .child(render_track_row(
                content,
                columns,
                playback,
                theme,
                cx,
                |this, index, _, cx| this.play_from(index, cx),
            ))
            .into_any_element()
    }
}
