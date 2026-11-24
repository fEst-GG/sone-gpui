use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::PlaylistView;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::library::track_list::{
    render_cell, render_page_column, render_skeleton_row, render_track_grid, Column,
};
use crate::library::track_row::TrackRow;

impl PlaylistView {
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

    pub(super) fn render_row(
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
        let row = TrackRow {
            has_date_column: self.is_user_playlist,
            ..TrackRow::new(index, self.menu_target(index, track), self.player.read(cx))
        };
        render_page_column()
            .px_8()
            .child(row.render(theme, cx, |this, index, cx| this.play_from(index, cx)))
            .into_any_element()
    }
}
