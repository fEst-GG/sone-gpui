use gpui_kit::*;

use super::MixView;
use crate::appearance::DerivedTheme;
use crate::artwork::{ImageKind, TidalImage};
use crate::library::track_rows::TrackColumns;
use crate::menu::MenuTarget;
use crate::pages::controls::{
    render_action_buttons, render_play_button, render_source_buttons, ActionButton,
};
use crate::pages::detail_header::{is_column_header_pinned, ControlSet, StickyHeader};

impl MixView {
    pub(super) fn render_sticky_header(
        &self,
        header_height: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> StickyHeader {
        let control_set = ControlSet::resolve(cx);
        let source = (self.source_kind(), self.mix_id.as_str());
        let buttons = match control_set {
            ControlSet::Play => render_play_button(
                "mix-bar",
                source,
                &self.player,
                cx,
                |this: &mut Self, cx| this.play(None, false, cx),
            )
            .into_any_element(),
            ControlSet::Essential | ControlSet::All => render_source_buttons(
                "mix-bar",
                source,
                &self.player,
                cx,
                |this: &mut Self, cx| this.play(None, false, cx),
                |this: &mut Self, cx| this.play(None, true, cx),
            )
            .into_any_element(),
        };
        let more = ActionButton::more(MenuTarget::Media(self.resolve_media_target()))
            .selector("mix-bar-More");
        let actions = match control_set {
            ControlSet::Play | ControlSet::Essential => vec![more],
            ControlSet::All => vec![
                ActionButton::add_to_library(self.heart_target(), cx).selector("mix-bar-Add"),
                ActionButton::share(format!("https://tidal.com/mix/{}", self.mix_id))
                    .selector("mix-bar-Share"),
                more,
            ],
        };
        let controls = div()
            .flex()
            .items_center()
            .gap_6()
            .child(buttons)
            .child(render_action_buttons(actions, theme));
        let header = StickyHeader::new(
            self.render_bar_cover(theme),
            self.title(),
            controls.into_any_element(),
            theme,
        )
        .with_scrolled_page(&self.scroll.0);
        match is_column_header_pinned(&self.scroll.0, header_height, &self.tracks_size, cx) {
            true => header.column_header(TrackColumns::PLAYLIST, theme, cx),
            false => header,
        }
    }

    fn render_bar_cover(&self, theme: &DerivedTheme) -> AnyElement {
        match self.image() {
            Some(image) => TidalImage::new(Some(image), ImageKind::Album).into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(match self.is_track_radio() {
                            true => "icons/radio.svg",
                            false => "icons/music.svg",
                        })
                        .size(px(20.))
                        .text_color(theme.text_faint),
                )
                .into_any_element(),
        }
    }
}
