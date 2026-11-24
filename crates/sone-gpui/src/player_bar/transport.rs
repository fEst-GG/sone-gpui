use gpui_kit::base::{Slider, SliderIndicator, SliderTrack};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{render_mode_button, render_round_button, PlayerBar};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::format::format_time;
use crate::playback::Repeat;

impl PlayerBar {
    pub(super) fn render_transport(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let player = self.player.read(cx);
        let is_playing = player.is_playing();
        let has_track = player.current_track().is_some();
        let (is_shuffled, repeat) = (player.is_shuffled(), player.repeat());
        let duration = player
            .current_track()
            .map_or(0., |track| track.duration as f32);
        let position = match self.drag_ratio {
            Some(ratio) => ratio * duration,
            None if duration > 0. => player.position_secs().min(duration),
            None => player.position_secs(),
        };
        let progress = if duration > 0. {
            (position / duration).clamp(0., 1.)
        } else {
            0.
        };
        let is_dragging = self.drag_ratio.is_some();
        let total_label = if !has_track {
            "0:00".to_string()
        } else if self.is_time_left_shown {
            format!("-{}", format_time((duration - position).max(0.)))
        } else {
            format_time(duration)
        };
        let accent = theme.accent;
        let fill = relative(progress);

        div()
            .w(relative(0.4))
            .max_w(px(600.))
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        render_mode_button(
                            "shuffle",
                            "icons/shuffle.svg",
                            is_shuffled,
                            None,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.player
                                .update(cx, |player, cx| player.toggle_shuffle(cx));
                        })),
                    )
                    .child(
                        render_round_button("previous", "icons/skip-back-filled.svg", 18., theme)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.player
                                    .update(cx, |player, cx| player.play_previous(cx));
                            })),
                    )
                    .child(
                        div()
                            .id("play-pause")
                            .size(px(36.))
                            .rounded_full()
                            .bg(theme.text_primary)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .child(
                                svg()
                                    .path(if is_playing {
                                        "icons/pause-filled.svg"
                                    } else {
                                        "icons/play-filled.svg"
                                    })
                                    .size(px(17.))
                                    .when(!is_playing, |this| this.ml(px(2.)))
                                    .text_color(theme.bg_base),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.player.update(cx, |player, cx| player.toggle_play(cx));
                            })),
                    )
                    .child(
                        render_round_button("next", "icons/skip-forward-filled.svg", 18., theme)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.player.update(cx, |player, cx| player.play_next(cx));
                            })),
                    )
                    .child(
                        render_mode_button(
                            "repeat",
                            "icons/repeat.svg",
                            repeat != Repeat::Off,
                            (repeat == Repeat::One).then_some("1"),
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.player.update(cx, |player, cx| player.cycle_repeat(cx));
                        })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(theme.text_muted)
                    .text_size(px(11.))
                    .font_weight(TypeRole::LabelSmall.weight())
                    .child(
                        div()
                            .min_w(px(40.))
                            .text_right()
                            .child(format_time(position)),
                    )
                    .child(
                        div().group("scrubber").flex_1().child(
                            Slider::new(&self.seek_slider)
                                .w_full()
                                .cursor_pointer()
                                .child(
                                    SliderTrack::new(&self.seek_slider)
                                        .relative()
                                        .w_full()
                                        .h(px(17.))
                                        .flex()
                                        .items_center()
                                        .child(
                                            SliderIndicator::new(&self.seek_slider)
                                                .debug_selector(|| "seek-bar".into())
                                                .relative()
                                                .w_full()
                                                .h(px(5.))
                                                .rounded_full()
                                                .bg(theme.slider_track)
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left_0()
                                                        .w(fill)
                                                        .rounded_full()
                                                        .map(|this| {
                                                            if is_dragging {
                                                                this.top_0().h_full().bg(accent)
                                                            } else {
                                                                this.top(px(1.))
                                                                    .h(px(3.))
                                                                    .bg(theme.slider_fill)
                                                            }
                                                        })
                                                        .group_hover("scrubber", move |style| {
                                                            style.top_0().h_full().bg(accent)
                                                        }),
                                                )
                                                .when(!is_dragging, |this| {
                                                    this.child(render_track_edges(theme))
                                                }),
                                        )
                                        .child(
                                            div()
                                                .absolute()
                                                .top(px(2.5))
                                                .left(fill)
                                                .ml(px(-6.))
                                                .size(px(12.))
                                                .rounded_full()
                                                .bg(theme.text_primary)
                                                .shadow_md()
                                                .opacity(if is_dragging { 1. } else { 0. })
                                                .group_hover("scrubber", |style| style.opacity(1.)),
                                        ),
                                ),
                        ),
                    )
                    .child(
                        div()
                            .id("total-time")
                            .min_w(px(40.))
                            .cursor_pointer()
                            .child(total_label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if has_track {
                                    this.is_time_left_shown = !this.is_time_left_shown;
                                    cx.notify();
                                }
                            })),
                    ),
            )
    }
}

fn render_track_edges(theme: &DerivedTheme) -> Div {
    let render_edge = || {
        div()
            .absolute()
            .left_0()
            .right_0()
            .h(px(1.))
            .bg(theme.bg_elevated)
    };
    div()
        .absolute()
        .inset_0()
        .group_hover("scrubber", |style| style.invisible())
        .child(render_edge().top_0())
        .child(render_edge().bottom_0())
}
