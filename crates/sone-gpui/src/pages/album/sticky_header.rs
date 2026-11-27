use gpui_kit::*;

use super::{AlbumData, AlbumView};
use crate::appearance::DerivedTheme;
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::library::track_list::COLUMN_HEADER_HEIGHT;
use crate::library::track_rows::{render_track_header, TrackColumns};
use crate::menu::{MediaTarget, MenuTarget};
use crate::pages::controls::{
    render_action_buttons, render_play_button, render_source_buttons, ActionButton,
};
use crate::pages::detail_header::{is_scrolled_under, ControlSet, StickyHeader};
use crate::pages::json::JsonExt;
use crate::pages::page::{page_side_padding, render_page_container};
use crate::window_layout::AdaptiveLayout;

impl AlbumView {
    pub(super) fn render_sticky_header(
        &self,
        data: &AlbumData,
        header_height: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> StickyHeader {
        let control_set = ControlSet::resolve(cx);
        let source_id = self.album_id.to_string();
        let buttons = match control_set {
            ControlSet::Play => render_play_button(
                "album-bar",
                ("album", &source_id),
                &self.player,
                cx,
                |this: &mut Self, cx| this.play(None, false, cx),
            )
            .into_any_element(),
            ControlSet::Essential | ControlSet::All => render_source_buttons(
                "album-bar",
                ("album", &source_id),
                &self.player,
                cx,
                |this: &mut Self, cx| this.play(None, false, cx),
                |this: &mut Self, cx| this.play(None, true, cx),
            )
            .into_any_element(),
        };
        let controls = div()
            .flex()
            .items_center()
            .gap_6()
            .child(buttons)
            .child(self.render_bar_actions(control_set, theme, cx));
        let cover = data
            .album
            .text("cover")
            .and_then(|id| to_tidal_image_url(id, 640));
        let cover = TidalImage::new(cover, ImageKind::Album);
        let header = StickyHeader::new(
            cover.into_any_element(),
            self.title(),
            controls.into_any_element(),
            theme,
        )
        .with_scrolled_page(&self.scroll.0);
        match self.is_column_header_pinned(header_height, cx) {
            true => header.row(
                COLUMN_HEADER_HEIGHT,
                render_page_container()
                    .px(page_side_padding(cx))
                    .child(render_track_header(TrackColumns::ALBUM, theme, cx)),
            ),
            false => header,
        }
    }

    fn render_bar_actions(
        &self,
        control_set: ControlSet,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let more = ActionButton::more(MenuTarget::Media(MediaTarget::Album {
            album_id: self.album_id,
            title: self.title(),
        }))
        .selector("album-bar-More");
        let actions = div().flex().items_end().gap_6();
        match control_set {
            ControlSet::Play => actions.child(render_action_buttons(vec![more], theme)),
            ControlSet::Essential => actions
                .child(self.render_download())
                .child(render_action_buttons(vec![more], theme)),
            ControlSet::All => {
                let add =
                    ActionButton::add_to_library(self.heart_target(), cx).selector("album-bar-Add");
                let share =
                    ActionButton::share(format!("https://tidal.com/album/{}", self.album_id))
                        .selector("album-bar-Share");
                actions
                    .child(render_action_buttons(vec![add], theme))
                    .child(self.render_download())
                    .child(render_action_buttons(vec![share, more], theme))
            }
        }
    }

    fn is_column_header_pinned(&self, header_height: f32, cx: &App) -> bool {
        let Some(tracks_size) = self.tracks_size.get() else {
            return false;
        };
        let tracks_end = header_height + f32::from(tracks_size.height);
        !AdaptiveLayout::uses_mobile_shell(cx)
            && !is_scrolled_under(&self.scroll.0, tracks_end - COLUMN_HEADER_HEIGHT)
    }
}
