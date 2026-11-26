mod buttons;
mod scrubber;

use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::playback::{Player, PositionChanged, Repeat};
use buttons::{render_mode_button, render_round_button};
use scrubber::render_scrubber;

const MIN_WIDTH: f32 = 228.;

#[derive(Clone, Copy)]
pub struct TransportStyle {
    pub max_width: f32,
    pub skip_icon_size: f32,
    pub play_size: f32,
    pub play_icon_size: f32,
    pub time_size: f32,
    pub track_height: f32,
    pub idle_fill_top: f32,
    pub knob_size: f32,
    pub has_slider_border_edges: bool,
    pub can_toggle_time_left: bool,
}

impl TransportStyle {
    pub const PLAYER_BAR: Self = Self {
        max_width: 600.,
        skip_icon_size: 18.,
        play_size: 36.,
        play_icon_size: 17.,
        time_size: 11.,
        track_height: 5.,
        idle_fill_top: 1.,
        knob_size: 12.,
        has_slider_border_edges: false,
        can_toggle_time_left: true,
    };

    pub const MAXIMIZED: Self = Self {
        max_width: 800.,
        skip_icon_size: 20.,
        play_size: 40.,
        play_icon_size: 19.,
        time_size: 12.,
        track_height: 6.,
        idle_fill_top: 1.5,
        knob_size: 14.,
        has_slider_border_edges: true,
        can_toggle_time_left: false,
    };
}

pub struct TransportControls {
    player: Entity<Player>,
    style: TransportStyle,
    seek_slider: Entity<SliderState>,
    drag_ratio: Option<f32>,
    is_time_left_shown: bool,
    _seek_subscription: Subscription,
    _player_observation: Subscription,
    _position_subscription: Subscription,
}

impl TransportControls {
    pub fn new(player: Entity<Player>, style: TransportStyle, cx: &mut Context<Self>) -> Self {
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
        let position_subscription =
            cx.subscribe(&player, |_, _, _: &PositionChanged, cx| cx.notify());
        Self {
            player,
            style,
            seek_slider,
            drag_ratio: None,
            is_time_left_shown: false,
            _seek_subscription: seek_subscription,
            _player_observation: player_observation,
            _position_subscription: position_subscription,
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.drag_ratio.is_some()
    }

    #[cfg(test)]
    pub fn seek_slider(&self) -> &Entity<SliderState> {
        &self.seek_slider
    }
}

impl Render for TransportControls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let style = self.style;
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
        let theme = &theme;
        div()
            .w(relative(0.4))
            .min_w(px(MIN_WIDTH))
            .max_w(px(style.max_width))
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
                        render_round_button(
                            "previous",
                            "icons/skip-back-filled.svg",
                            style.skip_icon_size,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.player
                                .update(cx, |player, cx| player.play_previous(cx));
                        })),
                    )
                    .child(
                        div()
                            .id("play-pause")
                            .debug_selector(|| "play-pause".to_string())
                            .size(px(style.play_size))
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
                                    .size(px(style.play_icon_size))
                                    .when(!is_playing, |this| this.ml(px(2.)))
                                    .text_color(theme.bg_base),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.player.update(cx, |player, cx| player.toggle_play(cx));
                            })),
                    )
                    .child(
                        render_round_button(
                            "next",
                            "icons/skip-forward-filled.svg",
                            style.skip_icon_size,
                            theme,
                        )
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
            .child(render_scrubber(
                &style,
                &self.seek_slider,
                scrubber::ScrubberState {
                    position,
                    duration,
                    has_track,
                    is_dragging: self.is_dragging(),
                    is_time_left_shown: self.is_time_left_shown,
                },
                theme,
                cx,
            ))
    }
}

impl TransportControls {
    fn toggle_time_left(&mut self, cx: &mut Context<Self>) {
        self.is_time_left_shown = !self.is_time_left_shown;
        cx.notify();
    }
}
