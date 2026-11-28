use gpui_kit::*;

use super::FavoritesView;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::library::sort_label::{render_order_label, render_sort_label};
use crate::library::track_list::{render_cell, render_page_column, render_track_grid, Column};
use crate::library::track_rows::TrackColumns;
use crate::library::track_sort::SortColumn;
use crate::window_layout::AdaptiveLayout;

impl FavoritesView {
    pub(super) fn render_column_header(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if AdaptiveLayout::uses_mobile_shell(cx) {
            return div().into_any_element();
        }
        let fitted_columns = TrackColumns::FAVORITES.fit_to_layout(cx);
        let columns = [
            (Column::Title, SortColumn::Name, "TITLE"),
            (Column::Artist, SortColumn::Artist, "ARTIST"),
            (Column::Album, SortColumn::Album, "ALBUM"),
            (Column::DateAdded, SortColumn::Date, "DATE ADDED"),
            (Column::Duration, SortColumn::Length, "TIME"),
        ];
        let order = render_order_label(theme, cx, |this: &mut Self, cx| this.restore_order(cx));
        let cells: Vec<Div> = columns
            .into_iter()
            .filter(|(cell, ..)| match cell {
                Column::Artist => fitted_columns.has_artist,
                Column::Album => fitted_columns.has_album,
                Column::DateAdded => fitted_columns.has_date_added,
                Column::Duration => fitted_columns.has_duration,
                _ => true,
            })
            .map(|(cell, column, label)| {
                render_cell(cell).child(render_sort_label(
                    column,
                    label,
                    Some(self.sort),
                    theme,
                    cx,
                    |this: &mut Self, column, cx| this.sort_by(column, cx),
                ))
            })
            .collect();
        render_page_column()
            .px_8()
            .child(
                render_track_grid()
                    .pt(px(14.))
                    .pb_2p5()
                    .mb(px(11.))
                    .border_b_1()
                    .border_color(theme.bg_inset)
                    .text_size(px(12.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .text_color(theme.text_muted)
                    .child(render_cell(Column::Number).child(order))
                    .children(cells)
                    .child(render_cell(Column::Actions)),
            )
            .into_any_element()
    }
}
