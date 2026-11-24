use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::base::{Slider, SliderIndicator, SliderTrack};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::StreamInfo;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::format::format_time;
use crate::library::{format_artist_names, format_display_title};
use crate::playback::Player;

const WHEEL_STEP: f32 = 0.05;

pub struct VolumeSlider {
    player: Entity<Player>,
    pre_mute_volume: f32,
    slider: Entity<SliderState>,
    _slider_subscription: Subscription,
    _player_observation: Subscription,
}

impl VolumeSlider {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let slider = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.01));
        let slider_subscription = cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            this.set_volume(value.end(), cx);
        });
        let player_observation = cx.observe(&player, |_, _, cx| cx.notify());
        Self {
            player,
            pre_mute_volume: 0.,
            slider,
            _slider_subscription: slider_subscription,
            _player_observation: player_observation,
        }
    }

    fn volume(&self, cx: &App) -> f32 {
        self.player.read(cx).volume()
    }

    fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        let volume = volume.clamp(0., 1.);
        if volume == self.volume(cx) {
            return;
        }
        self.player
            .update(cx, |player, cx| player.set_volume(volume, cx));
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        let (volume, pre_mute_volume) = resolve_mute_toggle(self.volume(cx), self.pre_mute_volume);
        self.pre_mute_volume = pre_mute_volume;
        self.set_volume(volume, cx);
    }
}

impl Render for VolumeSlider {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let volume = self.volume(cx);
        let icon = if volume == 0. {
            "icons/volume-x.svg"
        } else if volume < 0.5 {
            "icons/volume-1.svg"
        } else {
            "icons/volume-2.svg"
        };
        let fill = relative(volume);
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
                let volume = this.volume(cx);
                this.set_volume(((volume + step) * 100.).round() / 100., cx);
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
    player: Entity<Player>,
    volume_slider: Entity<VolumeSlider>,
    seek_slider: Entity<SliderState>,
    drag_ratio: Option<f32>,
    is_time_left_shown: bool,
    _seek_subscription: Subscription,
    _player_observation: Subscription,
}

impl PlayerBar {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let seek_slider = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.001));
        let seek_subscription =
            cx.subscribe(
                &seek_slider,
                |this, _, event: &SliderEvent, cx| match event {
                    SliderEvent::Change(value) => {
                        this.drag_ratio = Some(value.end());
                        cx.notify();
                    }
                    SliderEvent::Release(value) => {
                        this.drag_ratio = None;
                        let ratio = value.end();
                        this.player.update(cx, |player, cx| {
                            let duration = player.current_track().map_or(0, |track| track.duration);
                            player.seek(ratio * duration as f32, cx);
                        });
                        cx.notify();
                    }
                },
            );
        let player_observation = cx.observe(&player, |_, _, cx| cx.notify());
        Self {
            volume_slider: cx.new(|cx| VolumeSlider::new(player.clone(), cx)),
            player,
            seek_slider,
            drag_ratio: None,
            is_time_left_shown: false,
            _seek_subscription: seek_subscription,
            _player_observation: player_observation,
        }
    }

    fn render_track_info(&self, theme: &DerivedTheme, cx: &App) -> AnyElement {
        let player = self.player.read(cx);
        let Some(track) = player.current_track() else {
            return div()
                .text_size(px(14.))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_faint)
                .child("No track playing")
                .into_any_element();
        };
        let source_name = player.source().map(|source| source.name.clone());
        div()
            .flex()
            .items_center()
            .gap_3()
            .min_w_0()
            .child(
                div()
                    .size(px(64.))
                    .flex_shrink_0()
                    .rounded_md()
                    .overflow_hidden()
                    .bg(theme.bg_surface_hover)
                    .shadow_lg()
                    .child(TidalImage::new(
                        track
                            .album
                            .as_ref()
                            .and_then(|album| album.cover.as_deref())
                            .and_then(|id| to_tidal_image_url(id, 160)),
                        ImageKind::Album,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.25))
                            .font_weight(TypeRole::TitleSmall.emphasized_weight())
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(format_display_title(track)),
                    )
                    .child(
                        div()
                            .mt(px(2.))
                            .text_size(px(11.))
                            .font_weight(TypeRole::BodySmall.weight())
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(format_artist_names(track)),
                    )
                    .when_some(source_name, |this, name| {
                        this.child(
                            div()
                                .mt(px(6.))
                                .flex()
                                .min_w_0()
                                .text_size(px(10.))
                                .font_weight(TypeRole::LabelSmall.weight())
                                .text_color(theme.text_faint)
                                .child(div().flex_shrink_0().child("Playing from\u{a0}"))
                                .child(div().underline().truncate().child(name)),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_transport(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.read(cx);
        let is_playing = player.is_playing();
        let has_track = player.current_track().is_some();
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
                    .child(render_round_button(
                        "shuffle",
                        "icons/shuffle.svg",
                        15.,
                        theme,
                    ))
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
                                                ),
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

impl Render for PlayerBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let player = self.player.read(cx);
        let has_track = player.current_track().is_some();
        let badge = resolve_quality_badge(
            player.stream_info(),
            player
                .current_track()
                .and_then(|track| track.audio_quality.as_deref()),
        );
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
                    .child(self.render_track_info(&theme, cx)),
            )
            .child(self.render_transport(&theme, cx))
            .child(
                div()
                    .w(relative(0.3))
                    .min_w(px(180.))
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_4()
                    .when_some(badge, |this, badge| {
                        this.child(render_quality_badge(&badge, &theme))
                    })
                    .child(render_icon_button("lyrics", "icons/mic-vocal.svg", &theme))
                    .child(self.volume_slider.clone())
                    .child(render_icon_button("queue", "icons/list-music.svg", &theme))
                    .when(has_track, |this| {
                        this.child(render_icon_button(
                            "maximize",
                            "icons/maximize-2.svg",
                            &theme,
                        ))
                    }),
            )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QualityTier {
    Max,
    HiFi,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct QualityBadge {
    tier: QualityTier,
    label: &'static str,
    detail: String,
}

fn resolve_quality_badge(
    stream_info: Option<&StreamInfo>,
    track_quality: Option<&str>,
) -> Option<QualityBadge> {
    let quality = stream_info
        .and_then(|info| info.audio_quality.as_deref())
        .filter(|quality| !quality.is_empty())
        .or(track_quality)?;
    let tier = match quality {
        "HI_RES_LOSSLESS" | "HI_RES" => QualityTier::Max,
        "LOSSLESS" => QualityTier::HiFi,
        _ => QualityTier::High,
    };
    let label = match tier {
        QualityTier::Max => "HI-RES LOSSLESS",
        QualityTier::HiFi => "LOSSLESS",
        QualityTier::High => "HIGH",
    };
    let mut parts = Vec::new();
    if let Some(info) = stream_info {
        if let Some(bit_depth) = info.bit_depth.filter(|depth| *depth > 0) {
            parts.push(format!("{bit_depth}-BIT"));
        }
        if let Some(sample_rate) = info.sample_rate.filter(|rate| *rate > 0) {
            parts.push(format_sample_rate(sample_rate));
        }
        if let Some(codec) = info.codec.as_deref().filter(|codec| !codec.is_empty()) {
            parts.push(codec.to_string());
        }
    }
    Some(QualityBadge {
        tier,
        label,
        detail: parts.join(" "),
    })
}

fn format_sample_rate(sample_rate: u32) -> String {
    if sample_rate < 1000 {
        return format!("{sample_rate}Hz");
    }
    if sample_rate.is_multiple_of(1000) {
        format!("{}kHz", sample_rate / 1000)
    } else {
        format!("{:.1}kHz", sample_rate as f32 / 1000.)
    }
}

fn render_quality_badge(badge: &QualityBadge, theme: &DerivedTheme) -> impl IntoElement {
    let (background, foreground) = match badge.tier {
        QualityTier::Max => (theme.accent, theme.on_accent),
        QualityTier::HiFi => (theme.accent.alpha(0.7), theme.on_accent),
        QualityTier::High => (theme.bg_button_hover, theme.text_primary),
    };
    div()
        .flex()
        .flex_col()
        .items_end()
        .gap(px(2.))
        .when(!badge.detail.is_empty(), |this| {
            this.child(
                div()
                    .text_size(px(9.))
                    .line_height(px(13.5))
                    .font_weight(TypeRole::LabelSmall.weight())
                    .text_color(theme.text_faint)
                    .child(badge.detail.clone()),
            )
        })
        .child(
            div()
                .px_2()
                .py(px(2.))
                .rounded(px(4.))
                .bg(background)
                .text_color(foreground)
                .text_size(px(9.))
                .line_height(px(9.))
                .font_weight(TypeRole::LabelSmall.emphasized_weight())
                .child(badge.label),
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
    use super::{resolve_mute_toggle, resolve_quality_badge, QualityBadge, QualityTier};
    use tidal_client::tidal_api::StreamInfo;

    fn make_stream_info(value: serde_json::Value) -> StreamInfo {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn muting_remembers_the_level_and_unmuting_restores_it() {
        assert_eq!(resolve_mute_toggle(0.7, 0.), (0., 0.7));
        assert_eq!(resolve_mute_toggle(0., 0.7), (0.7, 0.7));
    }

    #[test]
    fn unmuting_without_a_remembered_level_uses_half_volume() {
        assert_eq!(resolve_mute_toggle(0., 0.), (0.5, 0.));
    }

    #[test]
    fn the_badge_names_the_served_quality_and_its_format() {
        let info = make_stream_info(serde_json::json!({
            "url": "",
            "audioQuality": "HI_RES_LOSSLESS",
            "bitDepth": 24,
            "sampleRate": 44100,
            "codec": "FLAC",
        }));
        assert_eq!(
            resolve_quality_badge(Some(&info), Some("LOSSLESS")),
            Some(QualityBadge {
                tier: QualityTier::Max,
                label: "HI-RES LOSSLESS",
                detail: "24-BIT 44.1kHz FLAC".into(),
            })
        );
    }

    #[test]
    fn the_badge_falls_back_to_the_track_quality_before_the_stream_resolves() {
        assert_eq!(
            resolve_quality_badge(None, Some("LOSSLESS")),
            Some(QualityBadge {
                tier: QualityTier::HiFi,
                label: "LOSSLESS",
                detail: String::new(),
            })
        );
        assert_eq!(
            resolve_quality_badge(None, Some("HIGH")).map(|badge| badge.label),
            Some("HIGH")
        );
        assert!(resolve_quality_badge(None, None).is_none());
    }

    #[test]
    fn whole_kilohertz_rates_drop_the_decimal() {
        let info = make_stream_info(serde_json::json!({
            "url": "", "audioQuality": "LOSSLESS", "sampleRate": 48000
        }));
        assert_eq!(
            resolve_quality_badge(Some(&info), None).unwrap().detail,
            "48kHz"
        );
    }
}
