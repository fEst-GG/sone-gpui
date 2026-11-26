use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::base::{Slider, SliderIndicator, SliderTrack};
use gpui_kit::*;

use super::colors::VibrantColors;
use crate::playback::Player;

pub const BAR_LENGTH: f32 = 80.;
const BAR_THICKNESS: f32 = 6.;
const KNOB_SIZE: f32 = 12.;
const POPUP_RADIUS: f32 = 8.;
const POPUP_GAP: f32 = 4.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeAxis {
    Horizontal,
    Vertical,
}

pub struct MiniVolume {
    player: Entity<Player>,
    slider: Entity<SliderState>,
    axis: VolumeAxis,
    is_open: bool,
    is_dragging: bool,
    _slider_subscription: Subscription,
}

impl MiniVolume {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let slider = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.01));
        let subscription = cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            this.is_dragging = matches!(event, SliderEvent::Change(_));
            let volume = value.end();
            this.player
                .update(cx, |player, cx| player.set_volume(volume, cx));
            cx.notify();
        });
        Self {
            player,
            slider,
            axis: VolumeAxis::Vertical,
            is_open: false,
            is_dragging: false,
            _slider_subscription: subscription,
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn is_dragging(&self) -> bool {
        self.is_dragging
    }

    pub fn toggle(&mut self, axis: VolumeAxis, cx: &mut Context<Self>) {
        self.axis = axis;
        self.is_open = !self.is_open;
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.is_open {
            self.is_open = false;
            self.is_dragging = false;
            cx.notify();
        }
    }

    pub fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let volume = self.player.read(cx).volume();
        if !self.is_dragging && self.slider.read(cx).value().end() != volume {
            self.slider
                .update(cx, |slider, cx| slider.set_value(volume, window, cx));
        }
    }
}

pub fn render_popup_frame(axis: VolumeAxis, button_width: f32, button_height: f32) -> Div {
    let frame = div()
        .absolute()
        .occlude()
        .rounded(px(POPUP_RADIUS))
        .bg(rgba(0x1e1e1ef2))
        .flex();
    match axis {
        VolumeAxis::Horizontal => frame
            .left(px(button_width + POPUP_GAP))
            .top(relative(0.5))
            .mt(px(-(BAR_THICKNESS + 16.) / 2.))
            .px_3()
            .py_2()
            .items_center(),
        VolumeAxis::Vertical => frame
            .bottom(px(button_height + POPUP_GAP))
            .left(relative(0.5))
            .ml(px(-(BAR_THICKNESS + 16.) / 2.))
            .px_2()
            .py_3()
            .flex_col()
            .items_center(),
    }
}

pub fn render_bar(
    volume: &Entity<MiniVolume>,
    colors: &VibrantColors,
    cx: &mut App,
) -> impl IntoElement {
    let state = volume.read(cx);
    let (axis, slider) = (state.axis, state.slider.clone());
    let level = state.player.read(cx).volume();
    let fill = colors.text_secondary;
    let render_knob = || {
        div()
            .debug_selector(|| "mini-volume-knob".to_string())
            .absolute()
            .size(px(KNOB_SIZE))
            .rounded_full()
            .bg(rgb(0xffffff))
            .shadow_md()
    };
    let indicator = SliderIndicator::new(&slider)
        .debug_selector(|| "mini-volume-bar".to_string())
        .relative()
        .rounded_full()
        .bg(rgba(0xffffff33));
    match axis {
        VolumeAxis::Horizontal => Slider::new(&slider).horizontal().cursor_pointer().child(
            SliderTrack::new(&slider).axis(Axis::Horizontal).child(
                indicator
                    .w(px(BAR_LENGTH))
                    .h(px(BAR_THICKNESS))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .h_full()
                            .w(relative(level))
                            .rounded_full()
                            .bg(fill),
                    )
                    .child(
                        render_knob()
                            .top(px((BAR_THICKNESS - KNOB_SIZE) / 2.))
                            .left(relative(level))
                            .ml(px(-KNOB_SIZE / 2.)),
                    ),
            ),
        ),
        VolumeAxis::Vertical => Slider::new(&slider).vertical().cursor_pointer().child(
            SliderTrack::new(&slider).axis(Axis::Vertical).child(
                indicator
                    .h(px(BAR_LENGTH))
                    .w(px(BAR_THICKNESS))
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .w_full()
                            .h(relative(level))
                            .rounded_full()
                            .bg(fill),
                    )
                    .child(
                        render_knob()
                            .left(px((BAR_THICKNESS - KNOB_SIZE) / 2.))
                            .bottom(relative(level))
                            .mb(px(-KNOB_SIZE / 2.)),
                    ),
            ),
        ),
    }
}
