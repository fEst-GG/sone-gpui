use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::buttons::ButtonStyle;
use super::colors::VibrantColors;
use super::commands::leave_mini_player;
use super::layout::{fit_narrow_art, Metrics, NarrowControls};
use super::text::TextSizes;
use super::view::MiniView;
use super::volume::VolumeAxis;
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::library::track_cover_id;

const GAP: f32 = 6.;
const CONTROLS_GAP: f32 = 8.;
const ICON: f32 = 18.;
const ART_RADIUS: f32 = 2.;

pub(super) fn render_cover(track: &TidalTrack, size: f32, image_size: u32) -> Stateful<Div> {
    let url = track_cover_id(track).and_then(|id| to_tidal_image_url(id, image_size));
    div()
        .id("mini-art")
        .debug_selector(|| "mini-art".to_string())
        .size(px(size))
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(px(ART_RADIUS))
        .cursor_pointer()
        .on_click(|_, _, cx| {
            leave_mini_player(cx);
        })
        .child(TidalImage::new(url, ImageKind::Album).rounded(px(ART_RADIUS)))
}

impl MiniView {
    pub(super) fn render_narrow(
        &mut self,
        track: &TidalTrack,
        metrics: Metrics,
        colors: &VibrantColors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let controls = NarrowControls::for_width(metrics.width);
        let player = self.player.read(cx);
        let (is_playing, is_shuffled, repeat) =
            (player.is_playing(), player.is_shuffled(), player.repeat());
        let sizes = TextSizes {
            title: 15.,
            artist: 13.,
            source: None,
        };
        let button = ButtonStyle {
            width: 24.,
            height: 32.,
            icon: ICON,
            color: colors.text_secondary,
            has_active_hover: true,
        };
        div()
            .flex()
            .items_center()
            .gap(px(GAP))
            .size_full()
            .p(px(GAP))
            .child(render_cover(
                track,
                fit_narrow_art(metrics.content_width, metrics.height),
                160,
            ))
            .child(self.render_text_block(track, None, &sizes, colors))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap(px(CONTROLS_GAP))
                    .child(self.render_heart(track, ICON, colors, cx))
                    .when(controls.has_volume, |this| {
                        this.child(self.render_volume(VolumeAxis::Horizontal, button, colors, cx))
                    })
                    .when(controls.has_shuffle, |this| {
                        this.child(self.render_shuffle(is_shuffled, button, cx))
                    })
                    .when(controls.has_previous, |this| {
                        this.child(self.render_previous(button, cx))
                    })
                    .child(self.render_play(is_playing, colors, cx))
                    .when(controls.has_next, |this| {
                        this.child(self.render_next(button, cx))
                    })
                    .when(controls.has_repeat, |this| {
                        this.child(self.render_repeat(repeat, None, button, colors, cx))
                    })
                    .when(controls.has_share, |this| {
                        this.child(self.render_share(track, button))
                    }),
            )
    }
}
