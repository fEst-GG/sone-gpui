use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::buttons::ButtonStyle;
use super::colors::VibrantColors;
use super::commands::leave_mini_player;
use super::layout::{fit_full_art, Metrics};
use super::text::TextSizes;
use super::view::MiniView;
use super::volume::VolumeAxis;
use crate::animation::Motion;
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::library::track_cover_id;

const BUTTON: f32 = 36.;
const ICON: f32 = 20.;
const PLAY_BUTTON: f32 = 48.;
const PLAY_ICON: f32 = 24.;
const BADGE: f32 = 14.;
const OVERLAY_RADIUS: f32 = 8.;
const ART_RADIUS: f32 = 2.;

impl MiniView {
    pub(super) fn render_full(
        &mut self,
        track: &TidalTrack,
        metrics: Metrics,
        colors: &VibrantColors,
        inset: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let player = self.player.read(cx);
        let source = player.source().cloned();
        let size = fit_full_art(metrics.width, metrics.content_height, source.is_some());
        let sizes = TextSizes {
            title: 18.,
            artist: 14.,
            source: source.as_ref().map(|_| 12.),
        };
        let url = track_cover_id(track).and_then(|id| to_tidal_image_url(id, 640));
        let overlay = self.render_overlay(track, colors, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .p_2()
            .child(
                div()
                    .id("mini-art-area")
                    .debug_selector(|| "mini-art-area".to_string())
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(|_, _, cx| {
                        leave_mini_player(cx);
                    })
                    .child(
                        div()
                            .debug_selector(|| "mini-art".to_string())
                            .size(px(size))
                            .overflow_hidden()
                            .rounded(px(ART_RADIUS))
                            .child(TidalImage::new(url, ImageKind::Album).rounded(px(ART_RADIUS))),
                    )
                    .child(overlay),
            )
            .child(
                div()
                    .mt_2()
                    .flex_shrink_0()
                    .opacity(inset)
                    .child(self.progress.clone()),
            )
            .child(
                div()
                    .mt(px(6.))
                    .flex()
                    .items_start()
                    .gap_2()
                    .min_w_0()
                    .flex_shrink_0()
                    .child(self.render_text_block(track, source.as_ref(), &sizes, colors))
                    .child(self.render_heart(track, ICON, colors, cx)),
            )
    }

    fn render_overlay(
        &mut self,
        track: &TidalTrack,
        colors: &VibrantColors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let now = cx.background_executor().now();
        let player = self.player.read(cx);
        let (is_playing, is_shuffled, repeat) =
            (player.is_playing(), player.is_shuffled(), player.repeat());
        let is_bit_perfect = player.is_bit_perfect();
        let button = ButtonStyle {
            width: BUTTON,
            height: BUTTON,
            icon: ICON,
            color: rgba(0xffffffb3),
            has_active_hover: false,
        };
        let transport = ButtonStyle {
            color: rgba(0xffffffcc),
            ..button
        };
        let play_icon = match is_playing {
            true => "icons/pause-filled.svg",
            false => "icons/play-filled.svg",
        };
        div()
            .id("mini-overlay")
            .debug_selector(|| "mini-overlay".to_string())
            .absolute()
            .size_full()
            .opacity(if self.volume.read(cx).is_open() && !is_bit_perfect {
                1.
            } else {
                self.overlay.value(now)
            })
            .on_hover(cx.listener(|this, is_hovered: &bool, _, cx| {
                this.overlay.retarget(
                    f32::from(u8::from(*is_hovered)),
                    Motion::read(cx),
                    cx.background_executor().now(),
                );
                cx.notify();
            }))
            .child(
                div()
                    .absolute()
                    .size_full()
                    .rounded(px(OVERLAY_RADIUS))
                    .bg(colors.tint.alpha(0.4)),
            )
            .child(
                div()
                    .absolute()
                    .size_full()
                    .rounded(px(OVERLAY_RADIUS))
                    .bg(rgba(0x0000008c)),
            )
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap_6()
                            .child(self.render_previous(transport, cx))
                            .child(
                                div()
                                    .id("mini-play")
                                    .debug_selector(|| "mini-play".to_string())
                                    .size(px(PLAY_BUTTON))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .bg(rgba(0xffffff33))
                                    .hover(|style| style.bg(rgba(0xffffff4d)))
                                    .child(
                                        svg()
                                            .path(play_icon)
                                            .size(px(PLAY_ICON))
                                            .when(!is_playing, |this| this.ml(px(2.)))
                                            .text_color(rgb(0xffffff)),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.player.update(cx, |player, cx| player.toggle_play(cx));
                                    })),
                            )
                            .child(self.render_next(transport, cx)),
                    )
                    .child(
                        div()
                            .mt_3()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap_4()
                            .child(self.render_volume(VolumeAxis::Vertical, button, colors, cx))
                            .child(self.render_shuffle(is_shuffled, button, cx))
                            .child(self.render_repeat(repeat, Some(BADGE), button, colors, cx))
                            .child(self.render_share(track, button)),
                    ),
            )
    }
}
