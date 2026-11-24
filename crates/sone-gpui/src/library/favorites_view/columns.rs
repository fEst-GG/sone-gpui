use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{FavoritesView, SortColumn};
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};
use crate::library::track_list::{render_cell, render_page_column, render_track_grid, Column};

impl FavoritesView {
    fn render_sort_label(
        &self,
        column: SortColumn,
        label: &'static str,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hover_text = theme.accent;
        let icon = match (self.sort.column == column, self.sort.is_ascending) {
            (true, true) => Some("icons/chevron-up.svg"),
            (true, false) => Some("icons/chevron-down.svg"),
            (false, _) => None,
        };
        div()
            .id(label)
            .debug_selector(|| format!("sort-{column:?}"))
            .group(label)
            .flex()
            .items_center()
            .gap(px(2.))
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |style| style.text_color(hover_text))
            .child(render_tracked_line(label, 12., 0.1))
            .when_some(icon, |this, icon| {
                this.child(
                    svg()
                        .path(icon)
                        .size(px(14.))
                        .text_color(theme.text_muted)
                        .group_hover(label, move |style| style.text_color(hover_text)),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.sort_by(column, cx)))
    }

    pub(super) fn render_column_header(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let columns = [
            (Column::Title, SortColumn::Name, "TITLE"),
            (Column::Artist, SortColumn::Artist, "ARTIST"),
            (Column::Album, SortColumn::Album, "ALBUM"),
            (Column::DateAdded, SortColumn::Date, "DATE ADDED"),
            (Column::Duration, SortColumn::Length, "TIME"),
        ];
        let cells: Vec<Div> = columns
            .into_iter()
            .map(|(cell, column, label)| {
                render_cell(cell).child(self.render_sort_label(column, label, theme, cx))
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
                    .child(render_cell(Column::Number).child(render_tracked_line("#", 12., 0.1)))
                    .children(cells)
                    .child(render_cell(Column::Actions)),
            )
            .into_any_element()
    }
}
