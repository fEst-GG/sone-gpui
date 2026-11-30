use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::background::{render_background, BackdropLayer};
use super::controls::{ControlsVisibility, HIDE_DELAY};
use super::cover::{read_layers, render_cover, CoverLayers};
use super::cursor::hide_cursor;
use super::lyrics::MaximizedLyrics;
use super::state::MaximizedPlayer;
use super::tiers::Tier;
use crate::animation::{Curve, Motion, Transition};
use crate::appearance::DerivedTheme;
use crate::library::track_cover_id;
use crate::playback::Player;
use crate::player_bar::{TransportControls, TransportStyle, VolumeSlider};

pub(crate) const FADE_DURATION: Duration = Duration::from_millis(300);
const VOLUME_WIDTH: f32 = 130.;
const COLUMN_GAP: f32 = 28.;
const SOLO_GAP: f32 = 20.;

pub struct MaximizedView {
    pub(super) player: Entity<Player>,
    pub(super) state: Entity<MaximizedPlayer>,
    pub(super) transport: Entity<TransportControls>,
    pub(super) volume: Entity<VolumeSlider>,
    pub(super) controls: ControlsVisibility,
    controls_fade: Transition,
    hide_task: Option<Task<()>>,
    lyrics: Option<Entity<MaximizedLyrics>>,
    cover: CoverLayers,
    backdrop: BackdropLayer,
    was_open: bool,
    was_dragging: bool,
    _state_observation: Subscription,
    _subscriptions: [Subscription; 3],
}

impl MaximizedView {
    pub fn new(player: Entity<Player>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = MaximizedPlayer::global(cx);
        let transport =
            cx.new(|cx| TransportControls::new(player.clone(), TransportStyle::MAXIMIZED, cx));
        let volume = cx.new(|cx| VolumeSlider::new(player.clone(), VOLUME_WIDTH, cx));
        let subscriptions = [
            cx.observe(&player, |_, _, cx| cx.notify()),
            cx.observe_in(&transport, window, |this, _, window, cx| {
                this.follow_drag(window, cx)
            }),
            cx.observe_in(&volume, window, |this, _, window, cx| {
                this.follow_drag(window, cx)
            }),
        ];
        Self {
            _state_observation: Self::observe_state(&state, window, cx),
            player,
            state,
            transport,
            volume,
            controls: ControlsVisibility::new(),
            controls_fade: Transition::new(1., FADE_DURATION, Curve::Standard),
            hide_task: None,
            lyrics: None,
            cover: CoverLayers::default(),
            backdrop: BackdropLayer::default(),
            was_open: false,
            was_dragging: false,
            _subscriptions: subscriptions,
        }
    }

    fn observe_state(
        state: &Entity<MaximizedPlayer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.observe_in(state, window, |this, state, window, cx| {
            let is_open = state.read(cx).is_open();
            if is_open != this.was_open {
                this.was_open = is_open;
                match is_open {
                    true => this.enter(window, cx),
                    false => this.leave(window, cx),
                }
            }
            cx.notify();
        })
    }

    pub fn attach_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._state_observation = Self::observe_state(&self.state, window, cx);
        if self.was_open && !window.is_fullscreen() {
            window.toggle_fullscreen();
        }
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        self.controls = ControlsVisibility::new();
        self.was_dragging = false;
        self.controls_fade = Transition::new(1., FADE_DURATION, Curve::Standard);
        self.schedule_hide(window, cx);
    }

    fn leave(&mut self, window: &mut Window, _: &mut Context<Self>) {
        if window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        self.hide_task = None;
        self.lyrics = None;
        self.cover.reset();
        self.backdrop.reset();
    }

    pub(super) fn wake(
        &mut self,
        pointer: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_visible = self.controls.is_visible();
        if !self.controls.wake(pointer) {
            return;
        }
        if !was_visible {
            self.controls_fade
                .retarget(1., Motion::read(cx), cx.background_executor().now());
            cx.notify();
        }
        self.schedule_hide(window, cx);
    }

    fn schedule_hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hide_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(HIDE_DELAY).await;
            this.update_in(cx, |this, window, cx| this.expire_controls(window, cx))
                .ok();
        }));
    }

    fn is_dragging(&self, cx: &App) -> bool {
        self.transport.read(cx).is_dragging() || self.volume.read(cx).is_dragging()
    }

    fn expire_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_dragging = self.is_dragging(cx);
        self.controls.expire(is_dragging);
        if !self.controls.is_visible() {
            self.controls_fade
                .retarget(0., Motion::read(cx), cx.background_executor().now());
            window.defer(cx, hide_cursor);
        }
        cx.notify();
    }

    fn follow_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_dragging = self.is_dragging(cx);
        if is_dragging == self.was_dragging {
            return;
        }
        self.was_dragging = is_dragging;
        if !is_dragging {
            self.wake(None, window, cx);
        }
        cx.notify();
    }

    fn mount_lyrics(&mut self, cx: &mut Context<Self>) -> Option<Entity<MaximizedLyrics>> {
        if !self.state.read(cx).is_lyrics_shown() {
            self.lyrics = None;
            return None;
        }
        let player = self.player.clone();
        let lyrics = self
            .lyrics
            .get_or_insert_with(|| cx.new(|cx| MaximizedLyrics::new(player, cx)));
        Some(lyrics.clone())
    }
}

impl Render for MaximizedView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let track = self.player.read(cx).current_track().cloned();
        let Some(track) = track.filter(|_| self.state.read(cx).is_open()) else {
            return div().absolute().into_any_element();
        };
        let theme = *DerivedTheme::global(cx);
        let now = cx.background_executor().now();
        let viewport = window.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        let tier = Tier::for_width(width).config();
        let cover_id = track_cover_id(&track);
        let is_lyrics_shown = self.state.read(cx).is_lyrics_shown();
        let cover_size = tier.cover_size(is_lyrics_shown, width, height);
        read_layers(&mut self.cover, cover_id, cover_size, now, window, cx);
        self.backdrop
            .update(cover_id, width.max(height), theme.is_dark, window, cx);
        let fading = self.cover.is_fading(now) || self.controls_fade.is_running(now);
        if fading {
            window.request_animation_frame();
        }
        let lyrics = self.mount_lyrics(cx);
        let (_, lyrics_height) = tier.lyrics_size(width, height);
        let left = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(COLUMN_GAP))
            .when(is_lyrics_shown, |this| this.flex_shrink_0())
            .child(render_cover(&self.cover, cover_size, &theme, now))
            .child(self.render_track_info(&track, &tier, cover_size, &theme))
            .child(self.render_track_actions(&track, &tier, &theme));
        let center = div()
            .relative()
            .flex()
            .items_center()
            .map(|this| match is_lyrics_shown {
                true => this.w_full().px(px(tier.padding)).gap(px(tier.gap)),
                false => this.flex_col().gap(px(SOLO_GAP)),
            })
            .child(left)
            .children(lyrics.map(|lyrics| {
                div()
                    .debug_selector(|| "maximized-lyrics".to_string())
                    .flex_1()
                    .h(px(lyrics_height))
                    .child(lyrics)
            }));
        let base = if theme.is_dark {
            rgb(0x000000)
        } else {
            theme.bg_base
        };
        div()
            .id("maximized-player")
            .debug_selector(|| "maximized-player".to_string())
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(base)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.wake(Some(event.position), window, cx);
            }))
            .child(render_background(&self.backdrop, viewport, &theme))
            .child(center)
            .child(self.render_bar(&track, self.controls_fade.value(now), &theme, cx))
            .into_any_element()
    }
}
