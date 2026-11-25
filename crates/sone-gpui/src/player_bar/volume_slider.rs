use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::base::{Slider, SliderIndicator, SliderTrack};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::pages::measure::MeasuredBounds;
use crate::playback::Player;

const WHEEL_STEP: f32 = 0.05;
const KNOB_SIZE: f32 = 10.;
const LOCKED_OPACITY: f32 = 0.4;

pub struct VolumeSlider {
    player: Entity<Player>,
    width: f32,
    pre_mute_volume: f32,
    bounds: MeasuredBounds,
    is_dragging: bool,
    slider: Entity<SliderState>,
    _slider_subscription: Subscription,
    _player_observation: Subscription,
}

impl VolumeSlider {
    pub fn new(player: Entity<Player>, width: f32, cx: &mut Context<Self>) -> Self {
        let slider = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.01));
        let slider_subscription = cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            this.is_dragging = matches!(event, SliderEvent::Change(_)) && !this.is_locked(cx);
            this.set_volume(value.end(), cx);
            cx.notify();
        });
        let player_observation = cx.observe(&player, |_, _, cx| cx.notify());
        Self {
            player,
            width,
            pre_mute_volume: 0.,
            bounds: MeasuredBounds::default(),
            is_dragging: false,
            slider,
            _slider_subscription: slider_subscription,
            _player_observation: player_observation,
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.is_dragging
    }

    #[cfg(test)]
    pub fn slider_value(&self, cx: &App) -> f32 {
        self.slider.read(cx).value().end()
    }

    fn volume(&self, cx: &App) -> f32 {
        self.player.read(cx).volume()
    }

    fn is_locked(&self, cx: &App) -> bool {
        self.player.read(cx).is_bit_perfect()
    }

    fn displayed_volume(&self, cx: &App) -> f32 {
        if self.is_locked(cx) {
            return 1.;
        }
        self.volume(cx)
    }

    fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        let volume = volume.clamp(0., 1.);
        if self.is_locked(cx) || volume == self.volume(cx) {
            return;
        }
        self.player
            .update(cx, |player, cx| player.set_volume(volume, cx));
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        if self.is_locked(cx) {
            return;
        }
        let (volume, pre_mute_volume) = resolve_mute_toggle(self.volume(cx), self.pre_mute_volume);
        self.pre_mute_volume = pre_mute_volume;
        self.set_volume(volume, cx);
    }
}

impl Render for VolumeSlider {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let volume = self.displayed_volume(cx);
        let is_locked = self.is_locked(cx);
        if self.slider.read(cx).value().end() != volume {
            self.slider
                .update(cx, |slider, cx| slider.set_value(volume, window, cx));
        }
        let icon = if volume == 0. {
            "icons/volume-x.svg"
        } else if volume < 0.5 {
            "icons/volume-1.svg"
        } else {
            "icons/volume-2.svg"
        };
        let fill = relative(volume);
        let hover_text = theme.text_primary;
        let icon_color = if is_locked {
            theme.text_faint
        } else {
            theme.text_secondary
        };
        let is_active = self.is_dragging || self.bounds.contains(&window.mouse_position());
        let cursor = if is_locked {
            CursorStyle::OperationNotAllowed
        } else {
            CursorStyle::PointingHand
        };
        let bar_height = if is_active { 4. } else { 3. };
        div()
            .id("volume-slider")
            .w(px(self.width))
            .on_hover(cx.listener(|_, _: &bool, _, cx| cx.notify()))
            .child(self.bounds.probe())
            .flex()
            .items_center()
            .gap_2()
            .when(is_locked, |this| this.opacity(LOCKED_OPACITY))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                let delta = event.delta.pixel_delta(window.line_height()).y;
                if delta == px(0.) {
                    return;
                }
                let step = if delta > px(0.) {
                    WHEEL_STEP
                } else {
                    -WHEEL_STEP
                };
                let volume = this.volume(cx);
                this.set_volume(((volume + step) * 100.).round() / 100., cx);
            }))
            .child(
                div()
                    .id("volume-mute")
                    .flex_shrink_0()
                    .cursor(cursor)
                    .text_color(icon_color)
                    .when(!is_locked, |this| {
                        this.hover(move |style| style.text_color(hover_text))
                    })
                    .child(svg().path(icon).size(px(16.)).text_color(icon_color))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx))),
            )
            .child(
                Slider::new(&self.slider).flex_1().cursor(cursor).child(
                    SliderTrack::new(&self.slider)
                        .w_full()
                        .h(px(12.))
                        .flex()
                        .items_center()
                        .child(
                            SliderIndicator::new(&self.slider)
                                .debug_selector(|| "volume-bar".into())
                                .relative()
                                .w_full()
                                .h(px(bar_height))
                                .rounded_full()
                                .bg(theme.slider_track)
                                .child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .h_full()
                                        .w(fill)
                                        .rounded_full()
                                        .bg(if is_active {
                                            theme.accent
                                        } else {
                                            theme.slider_fill
                                        }),
                                )
                                .when(is_active, |this| {
                                    this.child(
                                        div()
                                            .debug_selector(|| "volume-knob".into())
                                            .absolute()
                                            .top(px((bar_height - KNOB_SIZE) / 2.))
                                            .left(fill)
                                            .ml(px(-KNOB_SIZE / 2.))
                                            .size(px(KNOB_SIZE))
                                            .rounded_full()
                                            .bg(theme.text_primary)
                                            .shadow_sm(),
                                    )
                                }),
                        ),
                ),
            )
    }
}

fn resolve_mute_toggle(volume: f32, pre_mute_volume: f32) -> (f32, f32) {
    if volume > 0. {
        (0., volume)
    } else if pre_mute_volume > 0. {
        (pre_mute_volume, pre_mute_volume)
    } else {
        (0.5, pre_mute_volume)
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_mute_toggle;

    #[test]
    fn muting_remembers_the_level_and_unmuting_restores_it() {
        assert_eq!(resolve_mute_toggle(0.7, 0.), (0., 0.7));
        assert_eq!(resolve_mute_toggle(0., 0.7), (0.7, 0.7));
    }

    #[test]
    fn unmuting_without_a_remembered_level_uses_half_volume() {
        assert_eq!(resolve_mute_toggle(0., 0.), (0.5, 0.));
    }
}
