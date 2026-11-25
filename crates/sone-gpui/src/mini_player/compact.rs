use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::buttons::ButtonStyle;
use super::colors::VibrantColors;
use super::layout::{
    fit_compact_art, has_compact_extras, has_compact_source, is_compact_volume_horizontal, Metrics,
};
use super::narrow::render_cover;
use super::text::TextSizes;
use super::view::MiniView;
use super::volume::VolumeAxis;

const ICON: f32 = 18.;
const BUTTON: f32 = 32.;
const BADGE: f32 = 10.;

impl MiniView {
    pub(super) fn render_compact(
        &mut self,
        track: &TidalTrack,
        metrics: Metrics,
        colors: &VibrantColors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (width, height) = (metrics.width, metrics.height);
        let player = self.player.read(cx);
        let (is_playing, is_shuffled, repeat) =
            (player.is_playing(), player.is_shuffled(), player.repeat());
        let source = player.source().cloned();
        let has_source = has_compact_source(height, source.is_some());
        let sizes = TextSizes {
            title: 16.,
            artist: 14.,
            source: has_source.then_some(12.),
        };
        let button = ButtonStyle {
            width: BUTTON,
            height: BUTTON,
            icon: ICON,
            color: colors.text_secondary,
            has_active_hover: true,
        };
        let has_extras = has_compact_extras(width);
        let axis = match is_compact_volume_horizontal(height) {
            true => VolumeAxis::Horizontal,
            false => VolumeAxis::Vertical,
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .px_2()
            .pt_2()
            .pb(px(12.))
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .min_w_0()
                    .min_h_0()
                    .flex_1()
                    .child(render_cover(
                        track,
                        fit_compact_art(width, metrics.content_height),
                        320,
                    ))
                    .child(self.render_text_block(
                        track,
                        source.as_ref().filter(|_| has_source),
                        &sizes,
                        colors,
                    ))
                    .child(self.render_heart(track, ICON, colors, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .gap(px(10.))
                    .when(has_extras, |this| {
                        this.child(self.render_volume(axis, button, colors, cx))
                    })
                    .child(self.render_shuffle(is_shuffled, button, cx))
                    .child(self.render_previous(button, cx))
                    .child(self.render_play(is_playing, colors, cx))
                    .child(self.render_next(button, cx))
                    .child(self.render_repeat(repeat, Some(BADGE), button, colors, cx))
                    .when(has_extras, |this| {
                        this.child(self.render_share(track, button))
                    }),
            )
    }
}
