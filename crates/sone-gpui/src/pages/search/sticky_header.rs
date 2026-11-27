use gpui_kit::*;

use super::SearchView;
use crate::appearance::DerivedTheme;
use crate::library::track_rows::TrackColumns;
use crate::navigation::SearchTab;
use crate::pages::detail_header::{is_column_header_pinned, StickyHeader};

const PAGE_SIDE_PADDING: f32 = 24.;

impl SearchView {
    pub(super) fn render_sticky_header(
        &self,
        header_height: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> StickyHeader {
        let header = StickyHeader::plain(
            self.render_tabs("search-bar-tab", cx).into_any_element(),
            theme,
        )
        .with_scrolled_page(&self.scroll.0)
        .with_side_padding(px(PAGE_SIDE_PADDING));
        let is_pinned = self.tab == SearchTab::Tracks
            && is_column_header_pinned(&self.scroll.0, header_height, &self.tracks_size, cx);
        match is_pinned {
            true => header.column_header(TrackColumns::PLAYLIST, theme, cx),
            false => header,
        }
    }
}
