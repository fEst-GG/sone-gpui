use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::base::{Slider, SliderIndicator, SliderTrack};
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

const WHEEL_STEP: f32 = 0.05;

pub struct VolumeSlider {
    volume: f32,
    pre_mute_volume: f32,
    slider: Entity<SliderState>,
    _slider_subscription: Subscription,
}

impl VolumeSlider {
    pub fn new(volume: f32, cx: &mut Context<Self>) -> Self {
        let slider = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.01));
        let subscription = cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            this.set_volume(value.end(), cx);
        });
        Self {
            volume,
            pre_mute_volume: 0.,
            slider,
            _slider_subscription: subscription,
        }
    }

    fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        let volume = volume.clamp(0., 1.);
        if volume == self.volume {
            return;
        }
        self.volume = volume;
        cx.notify();
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        let (volume, pre_mute_volume) = resolve_mute_toggle(self.volume, self.pre_mute_volume);
        self.pre_mute_volume = pre_mute_volume;
        self.set_volume(volume, cx);
    }
}

impl Render for VolumeSlider {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let icon = if self.volume == 0. {
            "icons/volume-x.svg"
        } else if self.volume < 0.5 {
            "icons/volume-1.svg"
        } else {
            "icons/volume-2.svg"
        };
        let fill = relative(self.volume);
        let hover_text = theme.text_primary;
        let accent = theme.accent;
        div()
            .id("volume-slider")
            .group("volume")
            .w(px(120.))
            .flex()
            .items_center()
            .gap_2()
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
                this.set_volume(((this.volume + step) * 100.).round() / 100., cx);
            }))
            .child(
                div()
                    .id("volume-mute")
                    .flex_shrink_0()
                    .cursor_pointer()
                    .text_color(theme.text_secondary)
                    .hover(move |style| style.text_color(hover_text))
                    .child(
                        svg()
                            .path(icon)
                            .size(px(16.))
                            .text_color(theme.text_secondary),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx))),
            )
            .child(
                Slider::new(&self.slider).flex_1().cursor_pointer().child(
                    SliderTrack::new(&self.slider)
                        .w_full()
                        .h(px(12.))
                        .flex()
                        .items_center()
                        .child(
                            SliderIndicator::new(&self.slider)
                                .relative()
                                .w_full()
                                .h(px(3.))
                                .group_hover("volume", |style| style.h(px(4.)))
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
                                        .bg(theme.slider_fill)
                                        .group_hover("volume", move |style| style.bg(accent)),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .top(px(-3.5))
                                        .left(fill)
                                        .ml(px(-5.))
                                        .size(px(10.))
                                        .rounded_full()
                                        .bg(theme.text_primary)
                                        .shadow_sm()
                                        .opacity(0.)
                                        .group_hover("volume", |style| style.opacity(1.)),
                                ),
                        ),
                ),
            )
    }
}

pub struct PlayerBar {
    volume_slider: Entity<VolumeSlider>,
}

impl PlayerBar {
    pub fn new(volume: f32, cx: &mut Context<Self>) -> Self {
        Self {
            volume_slider: cx.new(|cx| VolumeSlider::new(volume, cx)),
        }
    }
}

impl Render for PlayerBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        div()
            .h(px(90.))
            .flex_shrink_0()
            .bg(theme.bg_elevated)
            .border_t_1()
            .border_color(theme.border_subtle)
            .px_4()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .w(relative(0.3))
                    .min_w(px(180.))
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(TypeRole::BodyMedium.weight())
                            .text_color(theme.text_faint)
                            .child("No track playing"),
                    ),
            )
            .child(render_transport(&theme))
            .child(
                div()
                    .w(relative(0.3))
                    .min_w(px(180.))
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_4()
                    .child(render_icon_button("lyrics", "icons/mic-vocal.svg", &theme))
                    .child(self.volume_slider.clone())
                    .child(render_icon_button("queue", "icons/list-music.svg", &theme)),
            )
    }
}

fn render_transport(theme: &DerivedTheme) -> impl IntoElement {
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
                .child(render_round_button(
                    "shuffle",
                    "icons/shuffle.svg",
                    15.,
                    theme,
                ))
                .child(render_round_button(
                    "previous",
                    "icons/skip-back-filled.svg",
                    18.,
                    theme,
                ))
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
                                .path("icons/play-filled.svg")
                                .size(px(17.))
                                .ml(px(2.))
                                .text_color(theme.bg_base),
                        ),
                )
                .child(render_round_button(
                    "next",
                    "icons/skip-forward-filled.svg",
                    18.,
                    theme,
                ))
                .child(render_round_button(
                    "repeat",
                    "icons/repeat.svg",
                    15.,
                    theme,
                )),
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
                .child(div().min_w(px(40.)).text_right().child("0:00"))
                .child(
                    div().flex_1().h(px(17.)).flex().items_center().child(
                        div()
                            .w_full()
                            .h(px(5.))
                            .rounded_full()
                            .bg(theme.slider_track),
                    ),
                )
                .child(div().min_w(px(40.)).child("0:00")),
        )
}

fn render_round_button(
    id: &'static str,
    icon: &'static str,
    icon_size: f32,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let hover_bg = theme.border_subtle;
    div()
        .id(id)
        .size(px(32.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .child(
            svg()
                .path(icon)
                .size(px(icon_size))
                .text_color(theme.text_secondary),
        )
}

fn render_icon_button(id: &'static str, icon: &'static str, theme: &DerivedTheme) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .child(svg().path(icon).size(px(16.)).text_color(theme.text_faint))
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
