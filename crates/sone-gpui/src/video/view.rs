use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::controls::{render_play_button, render_seek_bar, render_status};
use super::{VideoPlayer, VideoSession, VideoStatus};
use crate::animation::{Curve, Transition};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::icon_button::{IconButton, IconTone};
use crate::library::format_artist_names;
use crate::maximized_player::{ControlsVisibility, FADE_DURATION};
use crate::playback::Player;
use crate::player_bar::VolumeSlider;

const PANEL_MARGIN: f32 = 48.;
const PANEL_MAX_WIDTH: f32 = 1280.;
const PANEL_CONTROLS_HEIGHT: f32 = 104.;
const VOLUME_WIDTH: f32 = 96.;
const ASPECT_RATIO: f32 = 16. / 9.;

pub struct VideoView {
    pub(super) video_player: Entity<VideoPlayer>,
    seek_slider: Entity<SliderState>,
    pub(super) volume: Entity<VolumeSlider>,
    pub(super) drag_ratio: Option<f32>,
    pub(super) controls: ControlsVisibility,
    pub(super) controls_fade: Transition,
    pub(super) hide_task: Option<Task<()>>,
    pub(super) was_dragging: bool,
    has_session: bool,
    was_maximized: bool,
    has_entered_fullscreen: bool,
    _subscriptions: [Subscription; 4],
}

impl VideoView {
    pub fn new(player: Entity<Player>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let video_player = VideoPlayer::global(cx);
        let seek_slider = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.001));
        let volume = cx.new(|cx| VolumeSlider::new(player, VOLUME_WIDTH, cx));
        let subscriptions = [
            cx.observe(&video_player, |_, _, cx| cx.notify()),
            cx.observe_in(&video_player, window, |this, video_player, window, cx| {
                let video_player = video_player.read(cx);
                let (is_maximized, has_session) = (
                    video_player.is_maximized(),
                    video_player.session().is_some(),
                );
                if is_maximized != this.was_maximized {
                    this.was_maximized = is_maximized;
                    this.follow_maximized(is_maximized, window);
                    this.reset_controls(window, cx);
                }
                if has_session != this.has_session {
                    this.has_session = has_session;
                    if has_session {
                        this.reset_controls(window, cx);
                    }
                }
            }),
            cx.observe_in(&volume, window, |this, _, window, cx| {
                this.follow_drag(window, cx)
            }),
            cx.subscribe_in(
                &seek_slider,
                window,
                |this, _, event: &SliderEvent, window, cx| {
                    let is_seekable = this.video_player.read(cx).session().is_some_and(|session| {
                        matches!(session.status(), VideoStatus::Playing | VideoStatus::Paused)
                    });
                    match event {
                        SliderEvent::Change(value) => {
                            if is_seekable {
                                this.drag_ratio = Some(value.end());
                            }
                        }
                        SliderEvent::Release(value) => {
                            this.drag_ratio = None;
                            this.wake(None, window, cx);
                            if is_seekable {
                                let ratio = value.end();
                                this.video_player.update(cx, |video_player, cx| {
                                    let duration = video_player
                                        .session()
                                        .map_or(0., VideoSession::duration_secs);
                                    video_player.seek(ratio * duration, cx);
                                });
                            }
                        }
                    }
                    cx.notify();
                },
            ),
        ];
        Self {
            video_player,
            seek_slider,
            volume,
            drag_ratio: None,
            controls: ControlsVisibility::new(),
            controls_fade: Transition::new(1., FADE_DURATION, Curve::Standard),
            hide_task: None,
            was_dragging: false,
            has_session: false,
            was_maximized: false,
            has_entered_fullscreen: false,
            _subscriptions: subscriptions,
        }
    }

    fn follow_maximized(&mut self, is_maximized: bool, window: &mut Window) {
        match is_maximized {
            true if !window.is_fullscreen() => {
                window.toggle_fullscreen();
                self.has_entered_fullscreen = true;
            }
            false if self.has_entered_fullscreen => {
                self.has_entered_fullscreen = false;
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                }
            }
            _ => {}
        }
    }

    #[cfg(test)]
    pub(super) fn seek_slider(&self) -> &Entity<SliderState> {
        &self.seek_slider
    }

    #[cfg(test)]
    pub(super) fn drag_ratio(&self) -> Option<f32> {
        self.drag_ratio
    }

    fn render_controls(
        &self,
        session: &VideoSession,
        is_maximized: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let duration = session.duration_secs();
        let position = self
            .drag_ratio
            .map_or(session.position_secs(), |ratio| ratio * duration);
        let video = session.video();
        let maximize_icon = match is_maximized {
            true => "icons/minimize.svg",
            false => "icons/maximize.svg",
        };
        div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .opacity(self.controls_fade.value(cx.background_executor().now()))
            .px_4()
            .pt_2()
            .pb_3()
            .child(render_seek_bar(
                &self.seek_slider,
                position,
                duration,
                theme,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        render_play_button(session.status(), theme).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.video_player
                                    .update(cx, |video_player, cx| video_player.toggle_play(cx));
                            },
                        )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(TypeRole::TitleSmall.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(video.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme.text_muted)
                                    .truncate()
                                    .child(format_artist_names(video)),
                            ),
                    )
                    .child(self.volume.clone())
                    .child(
                        IconButton::new("video-maximize", maximize_icon)
                            .selector("video-maximize")
                            .tone(IconTone::Secondary)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.video_player.update(cx, |video_player, cx| {
                                    video_player.set_maximized(!is_maximized, cx);
                                });
                            })),
                    )
                    .child(
                        IconButton::new("video-close", "icons/x.svg")
                            .selector("video-close")
                            .tone(IconTone::Secondary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.video_player
                                    .update(cx, |video_player, cx| video_player.close(cx));
                            })),
                    ),
            )
            .when(!self.controls.is_visible(), |this| {
                this.child(
                    div()
                        .debug_selector(|| "video-controls-hidden".to_string())
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                            this.wake(Some(event.position), window, cx);
                        })),
                )
            })
    }
}

fn measure_panel_width(viewport: Size<Pixels>) -> f32 {
    let width = f32::from(viewport.width) - 2. * PANEL_MARGIN;
    let height = f32::from(viewport.height) - 2. * PANEL_MARGIN - PANEL_CONTROLS_HEIGHT;
    width.min(height * ASPECT_RATIO).clamp(0., PANEL_MAX_WIDTH)
}

impl Render for VideoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let video_player = self.video_player.read(cx);
        let Some(session) = video_player.session().cloned() else {
            return div().absolute().into_any_element();
        };
        let is_maximized = video_player.is_maximized();
        let surface = video_player.surface().clone();
        let theme = *DerivedTheme::global(cx);
        if self
            .controls_fade
            .is_running(cx.background_executor().now())
        {
            window.request_animation_frame();
        }
        let stage = div()
            .relative()
            .overflow_hidden()
            .bg(black())
            .child(surface)
            .children(render_status(session.status(), session.message()));
        let controls = self.render_controls(&session, is_maximized, &theme, cx);
        let body = match is_maximized {
            true => div()
                .size_full()
                .flex()
                .flex_col()
                .child(stage.flex_1().min_h_0())
                .child(controls.bg(theme.bg_elevated)),
            false => {
                let width = measure_panel_width(window.viewport_size());
                div()
                    .debug_selector(|| "video-panel".into())
                    .w(px(width))
                    .rounded_lg()
                    .overflow_hidden()
                    .shadow_lg()
                    .bg(theme.bg_elevated)
                    .child(stage.w_full().h(px(width / ASPECT_RATIO)))
                    .child(controls)
            }
        };
        div()
            .id("video-player")
            .debug_selector(|| "video-player".into())
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.wake(Some(event.position), window, cx);
            }))
            .map(|this| match is_maximized {
                true => this.bg(black()),
                false => this.bg(black().opacity(0.7)),
            })
            .child(body)
            .into_any_element()
    }
}
