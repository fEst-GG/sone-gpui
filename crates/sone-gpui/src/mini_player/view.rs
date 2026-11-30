use std::time::{Duration, Instant};

use gpui_kit::*;

use super::chrome::{build_shadows, render_edges, render_error, DRAG_STRIP, NARROW_DRAG_STRIP};
use super::colors::VibrantColors;
use super::geometry::{Tier, SHADOW_PADDING};
use super::layout::Metrics;
use super::progress::MiniProgress;
use super::volume::MiniVolume;
use super::MiniPlayer;
use crate::animation::{Curve, Motion, Transition};
use crate::appearance::blend_colors;
use crate::artwork::ArtworkCache;
use crate::collection::Library;
use crate::pages::measure::MeasuredSize;
use crate::playback::Player;
use crate::shell::pointer_exit::render_pointer_exit_listener;
use crate::toast::Toaster;

const CHROME_DURATION: Duration = Duration::from_millis(150);
const INSET_DURATION: Duration = Duration::from_millis(200);
const TINT_DURATION: Duration = Duration::from_millis(500);
const TIER_FADE_DELAY: Duration = Duration::from_millis(30);
const ERROR_DURATION: Duration = Duration::from_secs(4);

pub struct MiniView {
    pub(super) player: Entity<Player>,
    focus_handle: FocusHandle,
    pub(super) chrome: Transition,
    pub(super) inset: Transition,
    pub(super) overlay: Transition,
    pub(super) volume: Entity<MiniVolume>,
    pub(super) progress: Entity<MiniProgress>,
    error: Option<SharedString>,
    last_error_id: Option<usize>,
    error_task: Option<Task<()>>,
    pub(super) tier_fade: Transition,
    tier: Tier,
    tint: Transition,
    tint_from: Rgba,
    tint_to: Rgba,
    fade_task: Option<Task<()>>,
    area: Option<MeasuredSize>,
    _subscriptions: [Subscription; 5],
}

impl MiniView {
    pub fn new(player: Entity<Player>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let view = Self::build(player, None, window, cx);
        window.focus(&view.focus_handle, cx);
        view
    }

    pub fn embedded(player: Entity<Player>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(player, Some(MeasuredSize::default()), window, cx)
    }

    fn build(
        player: Entity<Player>,
        area: Option<MeasuredSize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let tint = VibrantColors::for_track(player.read(cx).current_track()).tint;
        let volume = cx.new(|cx| MiniVolume::new(player.clone(), cx));
        let progress = cx.new(|cx| MiniProgress::new(player.clone(), cx));
        Self {
            _subscriptions: [
                cx.observe(&player, |_, _, cx| cx.notify()),
                cx.observe(&volume, |_, _, cx| cx.notify()),
                cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
                cx.observe(&Toaster::global(cx), |this, toaster, cx| {
                    this.follow_toaster(&toaster, cx)
                }),
                cx.observe_window_bounds(window, |this, window, cx| {
                    if this.area.is_none() {
                        MiniPlayer::remember_bounds(window, cx);
                    }
                    cx.notify();
                }),
            ],
            volume,
            progress,
            overlay: Transition::new(0., INSET_DURATION, Curve::Standard),
            error: None,
            last_error_id: Toaster::global(cx)
                .read(cx)
                .latest_error()
                .map(|(id, _)| id),
            error_task: None,
            player,
            focus_handle,
            chrome: Transition::new(0., CHROME_DURATION, Curve::Standard),
            inset: Transition::new(0., INSET_DURATION, Curve::Standard),
            tier_fade: Transition::new(1., CHROME_DURATION, Curve::Standard),
            tier: Tier::Compact,
            tint: Transition::new(1., TINT_DURATION, Curve::Standard),
            tint_from: tint,
            tint_to: tint,
            fade_task: None,
            area,
        }
    }

    fn follow_hover(&mut self, is_hovered: bool, cx: &mut Context<Self>) {
        let (now, target) = (
            cx.background_executor().now(),
            f32::from(u8::from(is_hovered)),
        );
        self.chrome.retarget(target, Motion::read(cx), now);
        self.inset.retarget(target, Motion::read(cx), now);
        cx.notify();
    }

    #[cfg(test)]
    pub(super) fn tint_target(&self) -> Rgba {
        self.tint_to
    }

    fn follow_toaster(&mut self, toaster: &Entity<Toaster>, cx: &mut Context<Self>) {
        let Some((id, message)) = toaster.read(cx).latest_error() else {
            return;
        };
        if self.last_error_id == Some(id) {
            return;
        }
        self.last_error_id = Some(id);
        self.error = Some(message);
        self.error_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ERROR_DURATION).await;
            this.update(cx, |this, cx| {
                this.error = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn follow_tier(&mut self, tier: Tier, cx: &mut Context<Self>) {
        if tier == self.tier {
            return;
        }
        self.tier = tier;
        if Motion::read(cx).duration().is_zero() {
            self.tier_fade = Transition::new(1., CHROME_DURATION, Curve::Standard);
            return;
        }
        self.tier_fade = Transition::new(0., CHROME_DURATION, Curve::Standard);
        self.fade_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TIER_FADE_DELAY).await;
            this.update(cx, |this, cx| {
                this.tier_fade
                    .retarget(1., Motion::read(cx), cx.background_executor().now());
                cx.notify();
            })
            .ok();
        }));
    }

    fn follow_tint(&mut self, target: Rgba, motion: Motion, now: Instant) -> Rgba {
        if target != self.tint_to {
            self.tint_from = blend_colors(self.tint_from, self.tint_to, self.tint.value(now));
            self.tint_to = target;
            self.tint = Transition::new(0., TINT_DURATION, Curve::Standard);
            self.tint.retarget(1., motion, now);
        }
        blend_colors(self.tint_from, self.tint_to, self.tint.value(now))
    }

    fn handle_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match key {
            "space" => self.player.update(cx, |player, cx| player.toggle_play(cx)),
            "right" => self.player.update(cx, |player, cx| player.play_next(cx)),
            "left" => self
                .player
                .update(cx, |player, cx| player.play_previous(cx)),
            "escape" if self.area.is_none() => {
                MiniPlayer::global(cx).update(cx, |mini, cx| mini.close(cx))
            }
            _ => return false,
        }
        true
    }
}

impl Render for MiniView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ArtworkCache::schedule_eviction(cx);
        let now = cx.background_executor().now();
        let is_embedded = self.area.is_some();
        let viewport = self
            .area
            .as_ref()
            .and_then(MeasuredSize::get)
            .unwrap_or_else(|| window.viewport_size());
        let frame_inset = if is_embedded { 0. } else { 2. * SHADOW_PADDING };
        let width = (f32::from(viewport.width) - frame_inset).max(0.);
        let height = (f32::from(viewport.height) - frame_inset).max(0.);
        let tier = Tier::for_height(height);
        self.follow_tier(tier, cx);
        let track = self.player.read(cx).current_track().cloned();
        let colors = VibrantColors::for_track(track.as_ref());
        let tint = self.follow_tint(colors.tint, Motion::read(cx), now);
        let (chrome, inset) = (self.chrome.value(now), self.inset.value(now));
        let is_animating = [
            &self.chrome,
            &self.inset,
            &self.overlay,
            &self.tier_fade,
            &self.tint,
        ]
        .iter()
        .any(|transition| transition.is_running(now));
        if is_animating {
            window.request_animation_frame();
        }
        let handle_offset = match tier {
            _ if is_embedded => (0., 0.),
            Tier::Narrow => (NARROW_DRAG_STRIP * inset, 0.),
            _ => (0., DRAG_STRIP * inset),
        };
        let metrics = Metrics {
            width,
            height,
            content_width: width - handle_offset.0,
            content_height: height - handle_offset.1,
        };
        self.volume.update(cx, |volume, cx| volume.sync(window, cx));
        let content = div()
            .relative()
            .size_full()
            .pl(px(handle_offset.0))
            .pt(px(handle_offset.1))
            .opacity(self.tier_fade.value(now))
            .children(track.as_ref().map(|track| {
                match tier {
                    Tier::Narrow => self
                        .render_narrow(track, metrics, &colors, cx)
                        .into_any_element(),
                    Tier::Compact => self
                        .render_compact(track, metrics, &colors, cx)
                        .into_any_element(),
                    Tier::Full => self
                        .render_full(track, metrics, &colors, inset, cx)
                        .into_any_element(),
                }
            }));
        let container = div()
            .id("mini-container")
            .debug_selector(|| "mini-container".to_string())
            .group("mini")
            .relative()
            .size_full()
            .overflow_hidden()
            .shadow(build_shadows(is_embedded))
            .child(div().absolute().size_full().bg(colors.base))
            .child(div().absolute().size_full().bg(tint))
            .child(div().absolute().size_full().bg(colors.overlay))
            .child(content)
            .children((!is_embedded).then(|| self.render_drag_handle(tier, chrome)))
            .children((!is_embedded).then(|| self.render_close_button(&colors, chrome)))
            .children((!is_embedded).then(|| self.render_resize_grip(&colors, chrome)))
            .children(self.error.clone().map(render_error))
            .child(
                div()
                    .id("mini-hover")
                    .top_0()
                    .left_0()
                    .absolute()
                    .size_full()
                    .on_hover(cx.listener(|this, is_hovered: &bool, _, cx| {
                        this.follow_hover(*is_hovered, cx)
                    })),
            );
        let frame = match &self.area {
            Some(area) => div()
                .size_full()
                .child(area.probe())
                .child(div().size_full().child(container)),
            None => div()
                .size_full()
                .child(render_pointer_exit_listener())
                .child(render_edges())
                .child(div().size_full().p(px(SHADOW_PADDING)).child(container)),
        };
        div()
            .id("mini-player")
            .debug_selector(|| "mini-player".to_string())
            .relative()
            .size_full()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if this.handle_key(event.keystroke.key.as_str(), cx) {
                    cx.stop_propagation();
                }
            }))
            .child(frame)
    }
}
