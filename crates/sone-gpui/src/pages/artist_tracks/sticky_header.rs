use gpui_kit::*;

use super::{ArtistTracksView, TITLE};
use crate::appearance::DerivedTheme;
use crate::library::track_rows::TrackColumns;
use crate::pages::controls::{render_play_button, render_source_buttons};
use crate::pages::detail_header::{is_column_header_pinned, ControlSet, StickyHeader};

impl ArtistTracksView {
    pub(super) fn render_sticky_header(
        &self,
        header_height: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> StickyHeader {
        let source_id = self.source_id();
        let source = ("artist-tracks", source_id.as_str());
        let controls = match ControlSet::resolve(cx) {
            ControlSet::Play => render_play_button(
                "artist-tracks-bar",
                source,
                &self.player,
                cx,
                |this: &mut Self, cx| this.play(None, false, cx),
            )
            .into_any_element(),
            ControlSet::Essential | ControlSet::All => render_source_buttons(
                "artist-tracks-bar",
                source,
                &self.player,
                cx,
                |this: &mut Self, cx| this.play(None, false, cx),
                |this: &mut Self, cx| this.play(None, true, cx),
            )
            .into_any_element(),
        };
        let header = StickyHeader::new(None, TITLE, controls, theme)
            .with_scrolled_page(&self.scroll.0)
            .with_side_padding(px(32.));
        match is_column_header_pinned(&self.scroll.0, header_height, &self.tracks_size, cx) {
            true => header.column_header(TrackColumns::PLAYLIST, theme, cx),
            false => header,
        }
    }
}
