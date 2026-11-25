use std::time::{Duration, Instant};

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

use super::diagram::render_diagram;
use super::flow::{signal_summary, Verdict};
use super::model::SignalPathPanel;
use crate::appearance::{ease_emphasized, DerivedTheme};
use crate::now_playing::Transition;
use crate::playback::Player;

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
                        this.width.retarget(target, Instant::now());
                    }
                    cx.notify();
                }),
                cx.observe(&player, |_, _, cx| cx.notify()),
            ],
            player,
            panel,
            width: Transition::new(COMPACT_WIDTH, WIDTH_DURATION, ease_emphasized),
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
        let now = Instant::now();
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
            true => render_diagram(path.as_ref(), &summary, &theme, cx).into_any_element(),
            false => self
                .render_compact(path.as_ref(), stream_info.as_ref(), &summary, &theme, cx)
                .into_any_element(),
        };
        div()
            .id("signal-path")
            .debug_selector(|| "signal-path".to_string())
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000099))
                    .occlude()
                    .on_any_mouse_down(cx.listener(|this, _, _, cx| {
                        this.panel.update(cx, |panel, cx| panel.close(cx));
                    })),
            )
            .child(
                div()
                    .id("signal-path-panel")
                    .debug_selector(|| "signal-path-panel".to_string())
                    .occlude()
                    .relative()
                    .w(px(self.width.value(now)))
                    .overflow_hidden()
                    .rounded_xl()
                    .bg(theme.bg_elevated)
                    .shadow_2xl()
                    .child(
                        div()
                            .id("signal-path-close")
                            .debug_selector(|| "signal-path-close".to_string())
                            .absolute()
                            .top(px(12.))
                            .right(px(12.))
                            .size_8()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |style| style.bg(theme.bg_inset))
                            .tooltip(|window, cx| Tooltip::new("Close").build(window, cx))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.panel.update(cx, |panel, cx| panel.close(cx));
                            }))
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(18.))
                                    .text_color(theme.text_muted),
                            ),
                    )
                    .child(body),
            )
            .into_any_element()
    }
}

impl SignalPathView {
    pub fn collapse(&mut self, cx: &mut Context<Self>) {
        self.panel
            .update(cx, |panel, cx| panel.set_expanded(false, cx));
    }
}
