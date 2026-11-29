use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::controls::{add_arrow_steps, render_bar, render_toggle};
use super::TvNowPlaying;
use crate::appearance::DerivedTheme;
use crate::collection::HeartTarget;
use crate::menu::{MenuTarget, TrackTarget};
use crate::signal_path::SignalPathPanel;
use crate::tv::keys::{MediaCommand, VOLUME_STEP};
use crate::tv::menu::open_focused_menu;

impl TvNowPlaying {
    pub(super) fn render_actions(
        &self,
        track: &TidalTrack,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let heart = HeartTarget::for_track(track);
        let like_icon = match heart.is_favorite(cx) {
            true => "icons/heart-filled.svg",
            false => "icons/heart.svg",
        };
        let like_button = render_toggle(
            &self.ring,
            "tv-like",
            like_icon,
            heart.is_favorite(cx),
            theme,
        )
        .scroller(&self.scroll)
        .on_press(move |_, cx| heart.toggle(cx));
        let menu = MenuTarget::Track(Box::new(TrackTarget {
            track: track.clone(),
            playlist: None,
        }));
        let ring = self.ring.clone();
        let more_button = render_toggle(&self.ring, "tv-more", "icons/ellipsis.svg", false, theme)
            .scroller(&self.scroll)
            .menu(Some(menu))
            .on_press(move |window, cx| {
                open_focused_menu(&ring, window, cx);
            });
        let signal_path_button = render_toggle(
            &self.ring,
            "tv-signal-path",
            "icons/audio-waveform.svg",
            false,
            theme,
        )
        .scroller(&self.scroll)
        .on_press(|_, cx| {
            SignalPathPanel::global(cx).update(cx, |panel, cx| panel.open(cx));
        });
        let entity = cx.entity().downgrade();
        let lyrics_button = render_toggle(
            &self.ring,
            "tv-lyrics-toggle",
            "icons/mic-vocal.svg",
            self.lyrics.is_some(),
            theme,
        )
        .scroller(&self.scroll)
        .on_press(move |_, cx| {
            entity
                .update(cx, |screen, cx| screen.toggle_lyrics(cx))
                .ok();
        });
        div()
            .flex()
            .items_center()
            .gap_4()
            .child(like_button)
            .child(lyrics_button)
            .child(signal_path_button)
            .child(more_button)
    }

    pub(super) fn render_volume(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let player = self.player.read(cx);
        if player.is_bit_perfect() {
            return None;
        }
        let volume_bar = add_arrow_steps(
            render_bar(&self.ring, "tv-volume", player.volume(), theme),
            &self.player,
            MediaCommand::VolumeBy,
            VOLUME_STEP,
        )
        .scroller(&self.scroll);
        let icon = svg()
            .path("icons/volume-2.svg")
            .size(px(24.))
            .text_color(theme.text_muted);
        Some(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(icon)
                .child(div().w(px(320.)).child(volume_bar)),
        )
    }
}
