use gpui_kit::*;

use super::LibraryAllView;
use crate::appearance::DerivedTheme;
use crate::library::filter_input::FILTER_HEIGHT;
use crate::pages::detail_header::StickyHeader;
use crate::pages::page::{page_side_padding, render_page_container};

const FILTER_ROW_BOTTOM_PADDING: f32 = 24.;
pub(super) const FILTER_ROW_HEIGHT: f32 = FILTER_HEIGHT + FILTER_ROW_BOTTOM_PADDING;

impl LibraryAllView {
    pub(super) fn render_sticky_header(
        &self,
        heading: &str,
        theme: &DerivedTheme,
        cx: &App,
    ) -> StickyHeader {
        StickyHeader::new(
            None,
            heading.to_string(),
            self.sort_dropdown.clone().into_any_element(),
            theme,
        )
        .with_scrolled_page(&self.scroll.0)
        .row(
            FILTER_ROW_HEIGHT,
            render_page_container()
                .px(page_side_padding(cx))
                .pb(px(FILTER_ROW_BOTTOM_PADDING))
                .child(self.filter_input.clone()),
        )
    }
}
