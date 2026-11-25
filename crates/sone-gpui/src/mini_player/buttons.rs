use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::colors::VibrantColors;
use super::commands::share_track;
use super::view::MiniView;
use super::volume::{render_bar, render_popup_frame, VolumeAxis};
use crate::appearance::DerivedTheme;
use crate::collection::HeartTarget;
use crate::playback::Repeat;

const BIT_PERFECT_TOOLTIP: &str = "Volume disabled in bit-perfect mode";
const DISABLED_OPACITY: f32 = 0.3;

#[derive(Clone, Copy)]
pub(super) struct ButtonStyle {
    pub width: f32,
    pub height: f32,
    pub icon: f32,
    pub color: Rgba,
    pub has_active_hover: bool,
}

fn render_glyph(
    id: &'static str,
    icon: &'static str,
    style: ButtonStyle,
    color: Rgba,
    has_hover: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(|| id.to_string())
        .group(id)
        .relative()
        .w(px(style.width))
        .h(px(style.height))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(
            svg()
                .path(icon)
                .size(px(style.icon))
                .text_color(color)
                .when(has_hover, |this| {
                    this.group_hover(id, |this| this.text_color(rgb(0xffffff)))
                }),
        )
}

impl MiniView {
    pub(super) fn render_previous(
        &self,
        style: ButtonStyle,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        render_glyph(
            "mini-previous",
            "icons/skip-back-filled.svg",
            style,
            style.color,
            true,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.player
                .update(cx, |player, cx| player.play_previous(cx));
        }))
    }

    pub(super) fn render_next(&self, style: ButtonStyle, cx: &mut Context<Self>) -> Stateful<Div> {
        render_glyph(
            "mini-next",
            "icons/skip-forward-filled.svg",
            style,
            style.color,
            true,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.player.update(cx, |player, cx| player.play_next(cx));
        }))
    }

    pub(super) fn render_shuffle(
        &self,
        is_on: bool,
        style: ButtonStyle,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let accent = DerivedTheme::global(cx).accent;
        let color = if is_on { accent } else { style.color };
        render_glyph(
            "mini-shuffle",
            "icons/shuffle.svg",
            style,
            color,
            !is_on || style.has_active_hover,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.player
                .update(cx, |player, cx| player.toggle_shuffle(cx));
        }))
    }

    pub(super) fn render_repeat(
        &self,
        repeat: Repeat,
        badge_size: Option<f32>,
        style: ButtonStyle,
        colors: &VibrantColors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let accent = DerivedTheme::global(cx).accent;
        let color = if repeat == Repeat::Off {
            style.color
        } else {
            accent
        };
        let base = colors.base;
        render_glyph(
            "mini-repeat",
            "icons/repeat.svg",
            style,
            color,
            repeat == Repeat::Off || style.has_active_hover,
        )
        .when_some(
            badge_size.filter(|_| repeat == Repeat::One),
            |this, size| {
                this.child(
                    div()
                        .debug_selector(|| "mini-repeat-badge".to_string())
                        .absolute()
                        .top(px(-2.))
                        .right(px(-2.))
                        .size(px(size))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(accent)
                        .text_color(base)
                        .text_size(px(size * 0.55))
                        .line_height(relative(1.))
                        .font_weight(FontWeight::BOLD)
                        .child("1"),
                )
            },
        )
        .on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.player.update(cx, |player, cx| player.cycle_repeat(cx));
        }))
    }

    pub(super) fn render_share(&self, track: &TidalTrack, style: ButtonStyle) -> Stateful<Div> {
        let track = track.clone();
        render_glyph("mini-share", "icons/share-2.svg", style, style.color, true).on_click(
            move |_, _, cx| {
                cx.stop_propagation();
                share_track(&track, cx);
            },
        )
    }

    pub(super) fn render_heart(
        &self,
        track: &TidalTrack,
        icon: f32,
        colors: &VibrantColors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let target = HeartTarget::for_track(track);
        let is_favorite = target.is_favorite(cx);
        let accent = DerivedTheme::global(cx).accent;
        let style = ButtonStyle {
            width: icon,
            height: icon,
            icon,
            color: colors.text_secondary,
            has_active_hover: true,
        };
        let (path, color) = match is_favorite {
            true => ("icons/heart-filled.svg", accent),
            false => ("icons/heart.svg", style.color),
        };
        render_glyph("mini-heart", path, style, color, true)
            .debug_selector(move || format!("mini-heart-{is_favorite}"))
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                target.toggle(cx);
            })
    }

    pub(super) fn render_play(
        &self,
        is_playing: bool,
        colors: &VibrantColors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let icon = if is_playing {
            "icons/pause-filled.svg"
        } else {
            "icons/play-filled.svg"
        };
        div()
            .id("mini-play")
            .debug_selector(|| "mini-play".to_string())
            .size(px(32.))
            .flex_shrink_0()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(colors.text_primary)
            .child(
                svg()
                    .path(icon)
                    .size(px(18.))
                    .when(!is_playing, |this| this.ml(px(1.)))
                    .text_color(colors.base),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.player.update(cx, |player, cx| player.toggle_play(cx));
            }))
    }

    pub(super) fn render_volume(
        &self,
        axis: VolumeAxis,
        style: ButtonStyle,
        colors: &VibrantColors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let player = self.player.read(cx);
        let (is_bit_perfect, level) = (player.is_bit_perfect(), player.volume());
        let icon = match is_bit_perfect || level == 0. {
            true => "icons/volume-x.svg",
            false => "icons/volume-2.svg",
        };
        let is_open = self.volume.read(cx).is_open() && !is_bit_perfect;
        let button = render_glyph("mini-volume", icon, style, style.color, !is_bit_perfect)
            .when(is_bit_perfect, |this| {
                this.opacity(DISABLED_OPACITY)
                    .cursor(CursorStyle::OperationNotAllowed)
                    .tooltip(|window, cx| Tooltip::new(BIT_PERFECT_TOOLTIP).build(window, cx))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if !is_bit_perfect {
                    this.volume.update(cx, |volume, cx| volume.toggle(axis, cx));
                }
            }));
        let popup = is_open.then(|| {
            let volume = self.volume.clone();
            render_popup_frame(axis, style.width, style.height)
                .id("mini-volume-popup")
                .on_hover(cx.listener(|this, is_hovered: &bool, _, cx| {
                    if !is_hovered {
                        this.volume.update(cx, |volume, cx| volume.close(cx));
                    }
                }))
                .child(render_bar(&volume, colors, cx))
        });
        div()
            .relative()
            .flex_shrink_0()
            .child(button)
            .children(popup)
    }
}
