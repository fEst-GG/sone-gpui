use gpui_kit::*;

use super::header::{measure_filter_row, measure_tabs, COLUMN_HEADER_HEIGHT};
use super::{FavoritesTab, FavoritesView};
use crate::appearance::{render_loved_icon, DerivedTheme};
use crate::pages::controls::render_play_button;
use crate::pages::detail_header::{ControlSet, HeaderMetrics, StickyHeader};
use crate::pages::page::render_page_container;

impl FavoritesView {
    pub(super) fn render_sticky_header(
        &self,
        scroll_offset: Pixels,
        content_height: Pixels,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> StickyHeader {
        let metrics = HeaderMetrics::LOVED_TRACKS.resolve(cx);
        let controls = match ControlSet::resolve(cx) {
            ControlSet::Play => render_play_button(
                "favorites-bar",
                ("favorites", self.source_id()),
                &self.player,
                cx,
                |this: &mut Self, cx| this.play_all(cx),
            )
            .into_any_element(),
            ControlSet::Essential | ControlSet::All => {
                self.render_buttons("favorites-bar", cx).into_any_element()
            }
        };
        let cover = render_loved_icon(18., Corners::all(px(6.)));
        let header = StickyHeader::new(cover.into_any_element(), "Loved Tracks", controls, theme)
            .backdrop(scroll_offset, content_height)
            .row(
                measure_filter_row(metrics),
                render_page_container().child(self.render_filter_row(cx)),
            )
            .row(measure_tabs(metrics), self.render_tabs(cx));
        match self.tab == FavoritesTab::Tracks && !metrics.is_stacked() {
            true => header.row(COLUMN_HEADER_HEIGHT, self.render_column_header(theme, cx)),
            false => header,
        }
    }
}
