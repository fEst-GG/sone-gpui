use std::time::{Duration, Instant};

use gpui_kit::*;

use super::chrome::{render_edges, DRAG_STRIP, NARROW_DRAG_STRIP};
use super::colors::VibrantColors;
use super::geometry::{Tier, SHADOW_PADDING};
use super::layout::Metrics;
use super::progress::MiniProgress;
use super::volume::MiniVolume;
use super::MiniPlayer;
use crate::appearance::{blend_colors, ease_standard};
use crate::artwork::ArtworkCache;
use crate::collection::Library;
use crate::now_playing::Transition;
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
    _subscriptions: [Subscription; 5],
}

impl MiniView {
    pub fn new(player: Entity<Player>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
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
                cx.observe_window_bounds(window, |_, window, cx| {
                    MiniPlayer::remember_bounds(window, cx);
                    cx.notify();
                }),
            ],
            volume,
            progress,
            overlay: Transition::new(0., INSET_DURATION, ease_standard),
            error: None,
            last_error_id: Toaster::global(cx)
                .read(cx)
                .latest_error()
                .map(|(id, _)| id),
            error_task: None,
            player,
            focus_handle,
            chrome: Transition::new(0., CHROME_DURATION, ease_standard),
            inset: Transition::new(0., INSET_DURATION, ease_standard),
            tier_fade: Transition::new(1., CHROME_DURATION, ease_standard),
            tier: Tier::Compact,
            tint: Transition::new(1., TINT_DURATION, ease_standard),
            tint_from: tint,
            tint_to: tint,
            fade_task: None,
        }
    }

    fn follow_hover(&mut self, is_hovered: bool, cx: &mut Context<Self>) {
        let (now, target) = (Instant::now(), f32::from(u8::from(is_hovered)));
        self.chrome.retarget(target, now);
        self.inset.retarget(target, now);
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
        self.tier_fade = Transition::new(0., CHROME_DURATION, ease_standard);
        self.fade_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TIER_FADE_DELAY).await;
            this.update(cx, |this, cx| {
                this.tier_fade.retarget(1., Instant::now());
                cx.notify();
            })
            .ok();
        }));
    }

    fn follow_tint(&mut self, target: Rgba, now: Instant) -> Rgba {
        if target != self.tint_to {
            self.tint_from = blend_colors(self.tint_from, self.tint_to, self.tint.value(now));
            self.tint_to = target;
            self.tint = Transition::new(0., TINT_DURATION, ease_standard);
            self.tint.retarget(1., now);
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
            "escape" => MiniPlayer::global(cx).update(cx, |mini, cx| mini.close(cx)),
            _ => return false,
        }
        true
    }
}

impl Render for MiniView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ArtworkCache::schedule_eviction(cx);
        let now = Instant::now();
        let viewport = window.viewport_size();
        let inset = 2. * SHADOW_PADDING;
        let width = (f32::from(viewport.width) - inset).max(0.);
        let height = (f32::from(viewport.height) - inset).max(0.);
        let tier = Tier::for_height(height);
        self.follow_tier(tier, cx);
        let track = self.player.read(cx).current_track().cloned();
        let colors = VibrantColors::for_track(track.as_ref());
        let tint = self.follow_tint(colors.tint, now);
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
            Tier::Narrow => (NARROW_DRAG_STRIP * inset, 0.),
            _ => (0., DRAG_STRIP * inset),
        };
        let shadows = vec![
            build_shadow(2., 4., 8., 0.4),
            build_shadow(1., 3., 9., 0.25),
            build_shadow(1., 1., 2., 0.15),
        ];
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
            .shadow(shadows)
            .child(div().absolute().size_full().bg(colors.base))
            .child(div().absolute().size_full().bg(tint))
            .child(div().absolute().size_full().bg(colors.overlay))
            .child(content)
            .child(self.render_drag_handle(tier, chrome))
            .child(self.render_close_button(tier, &colors, chrome))
            .child(self.render_resize_grip(&colors, chrome))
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
            .child(render_pointer_exit_listener())
            .child(render_edges())
            .child(div().size_full().p(px(SHADOW_PADDING)).child(container))
    }
}

fn build_shadow(x: f32, y: f32, blur: f32, alpha: f32) -> BoxShadow {
    BoxShadow {
        color: hsla(0., 0., 0., alpha),
        offset: point(px(x), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }
}

fn render_error(message: SharedString) -> impl IntoElement {
    div()
        .debug_selector(|| "mini-error".to_string())
        .absolute()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .max_w(relative(0.9))
                .px_3()
                .py(px(6.))
                .rounded_md()
                .bg(rgba(0x7f1d1db3))
                .text_color(rgb(0xffffff))
                .text_size(px(11.))
                .line_height(px(16.5))
                .truncate()
                .child(message),
        )
}
