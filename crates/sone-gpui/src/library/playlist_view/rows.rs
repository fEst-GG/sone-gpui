use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::PlaylistView;
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};
use crate::library::track_list::{
    render_cell, render_page_column, render_skeleton_row, render_track_grid, Column,
};
use crate::library::track_rows::{render_track_row, RowContent, RowPlayback, TrackColumns};

impl PlaylistView {
    pub(super) fn render_column_header(&self, theme: &DerivedTheme) -> AnyElement {
        let render_label = |text: &'static str| {
            div()
                .whitespace_nowrap()
                .child(render_tracked_line(text, 12., 0.1))
        };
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

    pub(super) fn render_filter(&self) -> AnyElement {
        render_page_column()
            .px_8()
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
                .px_8()
                .child(render_skeleton_row(self.is_user_playlist, theme))
                .into_any_element();
        };
        let player = self.player.read(cx);
        let is_active = player.current_track().map(|current| current.id) == Some(track.id);
        let playback = RowPlayback {
            is_active,
            is_playing_here: is_active && player.is_playing(),
        };
        let columns = TrackColumns {
            date_added: self.is_user_playlist,
            ..TrackColumns::PLAYLIST
        };
        let content = RowContent {
            target: self.menu_target(index, track),
            ..RowContent::new(index, track)
        };
        render_page_column()
            .px_8()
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
