use std::rc::Rc;

use gpui_kit::component::v_virtual_list;
use gpui_kit::*;

use super::entry::LibraryEntry;
use super::view_mode::ListView;
use super::LibraryPanel;
use crate::appearance::DerivedTheme;

pub(super) const HEADER_HEIGHT: f32 = 22.;
pub(super) const ROW_GAP: f32 = 1.;
const LIST_ROW_HEIGHT: f32 = 56.;
const COMPACT_ROW_HEIGHT: f32 = 32.;
const LABEL_HEIGHT: f32 = 37.;
const BOTTOM_PADDING: f32 = 8.;
const SIDE_PADDING: f32 = 6.;

#[derive(Clone, Copy)]
struct RowLayout {
    is_grid: bool,
    columns: usize,
    cell_size: f32,
    item_height: f32,
    has_headers: bool,
}

impl RowLayout {
    fn leading_count(self) -> usize {
        usize::from(self.has_headers)
    }

    fn row_count(self, entry_count: usize) -> usize {
        entry_count.div_ceil(self.columns)
    }

    fn sizes(self, entry_count: usize) -> Rc<Vec<Size<Pixels>>> {
        let mut heights = Vec::new();
        if self.has_headers {
            heights.push(HEADER_HEIGHT);
        }
        heights.extend((0..self.row_count(entry_count)).map(|_| self.item_height));
        heights.push(BOTTOM_PADDING);
        Rc::new(
            heights
                .into_iter()
                .map(|height| size(px(0.), px(height)))
                .collect(),
        )
    }
}

impl LibraryPanel {
    fn measure_row_layout(&self, window_width: f32, cx: &App) -> RowLayout {
        let (cell_size, columns) = self.measure_cells(window_width, cx);
        let is_grid = self.view.is_grid() && !self.is_collapsed();
        let item_height = match (self.is_collapsed(), self.view) {
            (true, _) | (false, ListView::List) => LIST_ROW_HEIGHT + ROW_GAP,
            (false, ListView::CompactList) => COMPACT_ROW_HEIGHT + ROW_GAP,
            (false, ListView::Grid) => cell_size + LABEL_HEIGHT,
            (false, ListView::CompactGrid) => cell_size,
        };
        RowLayout {
            is_grid,
            columns: if is_grid { columns } else { 1 },
            cell_size,
            item_height,
            has_headers: self.has_column_headers(),
        }
    }

    pub(super) fn render_virtual_items(
        &self,
        entries: Rc<Vec<LibraryEntry>>,
        window_width: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let layout = self.measure_row_layout(window_width, cx);
        let theme = *theme;
        let sizes = layout.sizes(entries.len());
        v_virtual_list(
            cx.entity(),
            "library-rows",
            sizes,
            move |this, range, _, cx| {
                range
                    .map(|index| this.render_virtual_item(index, layout, &entries, &theme, cx))
                    .collect()
            },
        )
        .track_scroll(&self.scroll_handle)
        .size_full()
    }

    fn render_virtual_item(
        &self,
        index: usize,
        layout: RowLayout,
        entries: &[LibraryEntry],
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(row) = index.checked_sub(layout.leading_count()) else {
            return div()
                .px(px(SIDE_PADDING))
                .child(self.render_column_headers(theme))
                .into_any_element();
        };
        let start = row * layout.columns;
        let Some(chunk) = entries.get(start..) else {
            return div().into_any_element();
        };
        let cells = chunk
            .iter()
            .take(layout.columns)
            .map(|entry| self.render_entry(entry, layout.cell_size, theme, cx));
        let item = div().w_full().px(px(SIDE_PADDING));
        match layout.is_grid {
            false => item.pb(px(ROW_GAP)).children(cells),
            true => item.flex().flex_row().children(cells),
        }
        .into_any_element()
    }
}
