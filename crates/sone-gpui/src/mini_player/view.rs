use std::time::{Duration, Instant};

use gpui_kit::*;

use super::chrome::{render_edges, DRAG_STRIP, NARROW_DRAG_STRIP};
use super::colors::{blend, VibrantColors};
use super::geometry::{Tier, SHADOW_PADDING};
use super::MiniPlayer;
use crate::appearance::ease_standard;
use crate::now_playing::Transition;
use crate::playback::Player;
use crate::shell::pointer_exit::render_pointer_exit_listener;

const CHROME_DURATION: Duration = Duration::from_millis(150);
const PANEL_DURATION: Duration = Duration::from_millis(200);
const TINT_DURATION: Duration = Duration::from_millis(500);
const TIER_FADE_DELAY: Duration = Duration::from_millis(30);

pub struct MiniView {
    pub(super) player: Entity<Player>,
    focus_handle: FocusHandle,
    pub(super) chrome: Transition,
    pub(super) panel: Transition,
    tier_fade: Transition,
    tier: Tier,
    tint: Transition,
    tint_from: Rgba,
    tint_to: Rgba,
    fade_task: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl MiniView {
    pub fn new(player: Entity<Player>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let tint = VibrantColors::for_track(player.read(cx).current_track()).tint;
        Self {
            _subscriptions: [
                cx.observe(&player, |_, _, cx| cx.notify()),
                cx.observe_window_bounds(window, |_, window, cx| {
                    MiniPlayer::remember_bounds(window, cx);
                    cx.notify();
                }),
            ],
            player,
            focus_handle,
            chrome: Transition::new(0., CHROME_DURATION, ease_standard),
            panel: Transition::new(0., PANEL_DURATION, ease_standard),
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
        self.panel.retarget(target, now);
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
            self.tint_from = blend(self.tint_from, self.tint_to, self.tint.value(now));
            self.tint_to = target;
            self.tint = Transition::new(0., TINT_DURATION, ease_standard);
            self.tint.retarget(1., now);
        }
        blend(self.tint_from, self.tint_to, self.tint.value(now))
    }

    fn handle_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match key {
            "space" => self.player.update(cx, |player, cx| player.toggle_play(cx)),
            "right" => self.player.update(cx, |player, cx| player.play_next(cx)),
            "left" => self
                .player
                .update(cx, |player, cx| player.play_previous(cx)),
            "escape" => MiniPlayer::close_from_window(window, cx),
            _ => return false,
        }
        true
    }
}

impl Render for MiniView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        let (chrome, panel) = (self.chrome.value(now), self.panel.value(now));
        let is_animating = [&self.chrome, &self.panel, &self.tier_fade, &self.tint]
            .iter()
            .any(|transition| transition.is_running(now));
        if is_animating {
            window.request_animation_frame();
        }
        let handle_offset = match tier {
            Tier::Narrow => (NARROW_DRAG_STRIP * panel, 0.),
            _ => (0., DRAG_STRIP * panel),
        };
        let shadows = vec![
            build_shadow(2., 4., 8., 0.4),
            build_shadow(1., 3., 9., 0.25),
            build_shadow(1., 1., 2., 0.15),
        ];
        let content = div()
            .relative()
            .size_full()
            .pl(px(handle_offset.0))
            .pt(px(handle_offset.1))
            .opacity(self.tier_fade.value(now))
            .child(self.render_tier(tier, width, height, handle_offset, &colors, window, cx));
        let container = div()
            .id("mini-container")
            .debug_selector(|| "mini-container".to_string())
            .group("mini")
            .relative()
            .size_full()
            .overflow_hidden()
            .shadow(shadows)
            .on_hover(
                cx.listener(|this, is_hovered: &bool, _, cx| this.follow_hover(*is_hovered, cx)),
            )
            .child(div().absolute().size_full().bg(colors.base))
            .child(div().absolute().size_full().bg(tint))
            .child(div().absolute().size_full().bg(colors.overlay))
            .child(self.render_drag_handle(tier, chrome))
            .child(self.render_close_button(tier, &colors, chrome))
            .child(self.render_resize_grip(&colors, chrome))
            .child(content);
        div()
            .id("mini-player")
            .debug_selector(|| "mini-player".to_string())
            .relative()
            .size_full()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.handle_key(event.keystroke.key.as_str(), window, cx) {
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

impl MiniView {
    #[allow(clippy::too_many_arguments)]
    fn render_tier(
        &mut self,
        _tier: Tier,
        _width: f32,
        _height: f32,
        _handle_offset: (f32, f32),
        _colors: &VibrantColors,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
    }
}
