use gpui_kit::*;

use super::list::LEADING_ITEM_COUNT;
use super::PlaylistView;
use crate::appearance::DerivedTheme;
use crate::artwork::{ImageKind, TidalImage};
use crate::pages::controls::render_play_button;
use crate::pages::detail_header::{is_scrolled_under, ControlSet, StickyHeader};

impl PlaylistView {
    pub(super) fn render_sticky_header(
        &self,
        sizes: &[Size<Pixels>],
        scroll_offset: Pixels,
        content_height: Pixels,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> StickyHeader {
        let control_set = ControlSet::resolve(cx);
        let buttons = match control_set {
            ControlSet::Play => render_play_button(
                "playlist-bar",
                ("playlist", &self.playlist.uuid),
                &self.player,
                cx,
                |this: &mut Self, cx| this.play_first(cx),
            )
            .into_any_element(),
            ControlSet::Essential | ControlSet::All => {
                self.render_buttons("playlist-bar", cx).into_any_element()
            }
        };
        let controls = div()
            .flex()
            .items_center()
            .gap_6()
            .child(buttons)
            .child(self.render_actions(control_set, theme, cx));
        let cover = TidalImage::new(self.cover_url(), ImageKind::Playlist);
        let (filter_height, column_header_height) = (sizes[1].height, sizes[2].height);
        let header = StickyHeader::new(
            cover.into_any_element(),
            self.playlist.title.clone(),
            controls.into_any_element(),
            theme,
        )
        .backdrop(scroll_offset, content_height)
        .row(filter_height.into(), self.render_filter(cx));
        let tracks_end: Pixels = sizes[..LEADING_ITEM_COUNT + self.row_count()]
            .iter()
            .map(|size| size.height)
            .sum();
        let is_column_header_pinned = column_header_height > px(0.)
            && !is_scrolled_under(
                self.scroll_handle.base_handle(),
                (tracks_end - filter_height).into(),
            );
        match is_column_header_pinned {
            true => header.row(
                column_header_height.into(),
                self.render_column_header(theme, cx),
            ),
            false => header,
        }
    }
}
