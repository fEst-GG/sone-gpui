use std::time::Duration;

use gpui_kit::*;

use super::diagram::render_diagram;
use super::flow::{signal_summary, Verdict};
use super::model::SignalPathPanel;
use crate::animation::{Curve, Motion, Transition};
use crate::appearance::DerivedTheme;
use crate::modal::{CloseButton, Modal};
use crate::playback::{is_subscription_preview, Player};

pub const GREEN: u32 = 0x4ade80;
pub const RED: u32 = 0xf87171;
pub const AMBER: u32 = 0xfbbf24;
pub const AMBER_TEXT: u32 = 0xfcd34d;
pub const MONO: &str = "monospace";
const COMPACT_WIDTH: f32 = 480.;
const EXPANDED_WIDTH: f32 = 680.;
const WIDTH_DURATION: Duration = Duration::from_millis(500);

pub struct SignalPathView {
    player: Entity<Player>,
    pub(super) panel: Entity<SignalPathPanel>,
    width: Transition,
    is_expanded: bool,
    _subscriptions: [Subscription; 2],
}

impl SignalPathView {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let panel = SignalPathPanel::global(cx);
        Self {
            _subscriptions: [
                cx.observe(&panel, |this, panel, cx| {
                    let is_expanded = panel.read(cx).is_expanded();
                    if is_expanded != this.is_expanded {
                        this.is_expanded = is_expanded;
                        let target = match is_expanded {
                            true => EXPANDED_WIDTH,
                            false => COMPACT_WIDTH,
                        };
                        this.width.retarget(
                            target,
                            Motion::read(cx),
                            cx.background_executor().now(),
                        );
                    }
                    cx.notify();
                }),
                cx.observe(&player, |_, _, cx| cx.notify()),
            ],
            player,
            panel,
            width: Transition::new(COMPACT_WIDTH, WIDTH_DURATION, Curve::Emphasized),
            is_expanded: false,
        }
    }
}

pub fn verdict_colors(verdict: Verdict) -> (&'static str, Rgba, Rgba) {
    match verdict {
        Verdict::Pristine => ("PRISTINE", rgb(GREEN), rgb(GREEN)),
        Verdict::Lossy => ("LOSSY", rgb(RED), rgb(RED)),
        Verdict::Modified => ("MODIFIED", rgb(AMBER), rgb(AMBER_TEXT)),
    }
}

impl Render for SignalPathView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = self.panel.read(cx);
        if !panel.is_open() {
            return div().absolute().into_any_element();
        }
        let theme = *DerivedTheme::global(cx);
        let now = cx.background_executor().now();
        if self.width.is_running(now) {
            window.request_animation_frame();
        }
        let is_expanded = panel.is_expanded();
        let path = panel.path().cloned();
        let player = self.player.read(cx);
        let stream_info = player.stream_info().cloned();
        let track = player.current_track().cloned();
        let summary = signal_summary(path.as_ref(), stream_info.as_ref(), track.as_ref());
        let body = match is_expanded {
            true => render_diagram(
                path.as_ref(),
                &summary,
                is_subscription_preview(stream_info.as_ref()),
                &theme,
                cx,
            )
            .into_any_element(),
            false => self
                .render_compact(path.as_ref(), stream_info.as_ref(), &summary, &theme, cx)
                .into_any_element(),
        };
        let panel = self.panel.clone();
        let close =
            move |_: &mut Window, cx: &mut App| panel.update(cx, |panel, cx| panel.close(cx));
        let width = px(self.width.value(now));
        Modal::new("signal-path", close.clone())
            .panel(move |panel| {
                panel
                    .debug_selector(|| "signal-path-panel".to_string())
                    .relative()
                    .w(width)
            })
            .child(
                div()
                    .absolute()
                    .top(px(12.))
                    .right(px(12.))
                    .child(CloseButton::new("signal-path-close", close).tooltip("Close")),
            )
            .child(body)
            .into_any_element()
    }
}

impl SignalPathView {
    pub fn collapse(&mut self, cx: &mut Context<Self>) {
        self.panel
            .update(cx, |panel, cx| panel.set_expanded(false, cx));
    }
}
