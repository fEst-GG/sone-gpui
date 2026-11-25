use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::base::{Slider, SliderIndicator, SliderTrack};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::colors::VibrantColors;
use crate::format::format_time;
use crate::playback::{Player, PositionChanged};

const ROW_HEIGHT: f32 = 14.;
const TRACK_HEIGHT: f32 = 4.;
const KNOB_SIZE: f32 = 10.;
const TIME_WIDTH: f32 = 34.;
const TIME_SIZE: f32 = 11.;

pub struct MiniProgress {
    player: Entity<Player>,
    slider: Entity<SliderState>,
    drag_ratio: Option<f32>,
    _slider_subscription: Subscription,
    _position_subscription: Subscription,
}

impl MiniProgress {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let slider = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.001));
        let subscription = cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
            match event {
                SliderEvent::Change(value) => this.drag_ratio = Some(value.end()),
                SliderEvent::Release(value) => {
                    this.drag_ratio = None;
                    let ratio = value.end();
                    this.player.update(cx, |player, cx| {
                        let duration = player.current_track().map_or(0, |track| track.duration);
                        player.seek(ratio * duration as f32, cx);
                    });
                }
            }
            cx.notify();
        });
        let position_subscription =
            cx.subscribe(&player, |_, _, _: &PositionChanged, cx| cx.notify());
        Self {
            player,
            slider,
            drag_ratio: None,
            _slider_subscription: subscription,
            _position_subscription: position_subscription,
        }
    }
}

impl Render for MiniProgress {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.read(cx);
        let duration = player
            .current_track()
            .map_or(0., |track| track.duration as f32);
        let ratio = match self.drag_ratio {
            Some(ratio) => ratio,
            None if duration > 0. => (player.position_secs() / duration).clamp(0., 1.),
            None => 0.,
        };
        let colors = VibrantColors::for_track(player.current_track());
        let is_dragging = self.drag_ratio.is_some();
        let render_time = |text: String, is_start: bool| {
            div()
                .min_w(px(TIME_WIDTH))
                .when(is_start, |this| this.text_right())
                .text_size(px(TIME_SIZE))
                .line_height(px(16.5))
                .text_color(colors.text_muted)
                .child(text)
        };
        let fill = colors.text_primary;
        div()
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .child(render_time(format_time(ratio * duration), true))
            .child(
                Slider::new(&self.slider).flex_1().cursor_pointer().child(
                    SliderTrack::new(&self.slider)
                        .relative()
                        .w_full()
                        .h(px(ROW_HEIGHT))
                        .flex()
                        .items_center()
                        .child(
                            SliderIndicator::new(&self.slider)
                                .debug_selector(|| "mini-progress-bar".to_string())
                                .relative()
                                .w_full()
                                .h(px(TRACK_HEIGHT))
                                .rounded_full()
                                .bg(if colors.is_dark {
                                    rgba(0xffffff33)
                                } else {
                                    rgba(0x00000026)
                                })
                                .child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .h_full()
                                        .w(relative(ratio))
                                        .rounded_full()
                                        .bg(fill),
                                )
                                .when(is_dragging, |this| {
                                    this.child(
                                        div()
                                            .debug_selector(|| "mini-progress-knob".to_string())
                                            .absolute()
                                            .top(px((TRACK_HEIGHT - KNOB_SIZE) / 2.))
                                            .left(relative(ratio))
                                            .ml(px(-KNOB_SIZE / 2.))
                                            .size(px(KNOB_SIZE))
                                            .rounded_full()
                                            .bg(fill)
                                            .shadow_md(),
                                    )
                                }),
                        ),
                ),
            )
            .child(render_time(format_time(duration), false))
    }
}
