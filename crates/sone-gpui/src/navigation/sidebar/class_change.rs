use std::time::Instant;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{Sidebar, SidebarMode, NAV_LABEL_VEIL_LEFT};
use crate::animation::{Curve, Motion, Segment, Timing};
use crate::appearance::DerivedTheme;
use crate::redraw::render_cached;
use crate::window_layout::{ClassChange, LayoutClass, Shell};

const WIDTH_SEGMENT: Segment = Segment {
    start: 0.,
    end: 0.85,
};
const RAIL_WIDTH_SEGMENT: Segment = Segment {
    start: 0.25,
    end: 0.8,
};
const ENTER_WIDTH_SEGMENT: Segment = Segment {
    start: 0.2,
    end: 0.75,
};
const OPEN_WIDTH_SEGMENT: Segment = Segment {
    start: 0.,
    end: 0.7,
};
const VEIL_SEGMENT: Segment = Segment {
    start: 0.,
    end: 0.25,
};
const PANEL_REVEAL_SEGMENT: Segment = Segment {
    start: 0.25,
    end: 0.6,
};
const LABEL_REVEAL_SEGMENT: Segment = Segment {
    start: 0.55,
    end: 1.,
};

#[derive(Clone, Copy)]
pub(super) struct HeldMode {
    pub mode: SidebarMode,
    pub width: f32,
}

impl Sidebar {
    pub(super) fn rendered_mode(&self) -> SidebarMode {
        self.held_mode
            .map_or_else(|| self.shown_mode(), |held_mode| held_mode.mode)
    }

    pub(super) fn layout_width(&self) -> f32 {
        self.held_mode
            .map_or_else(|| self.target_width(), |held_mode| held_mode.width)
    }

    pub(super) fn is_overlay_shown(&self, now: Instant) -> bool {
        self.is_overlaid
            && (self.width.is_running(now) || self.held_mode.is_some() || self.is_veiling(now))
    }

    pub(super) fn is_veiling(&self, now: Instant) -> bool {
        self.nav_veil.is_running(now) || self.panel_veil.is_running(now)
    }

    pub(super) fn render_overlay(
        &self,
        sidebar: &Entity<Sidebar>,
        now: Instant,
        window: &Window,
        cx: &App,
    ) -> Div {
        let theme = DerivedTheme::global(cx);
        let (edge, layout_width) = (self.width.value(now), self.layout_width());
        let nav_height = f32::from(self.nav_bounds.get().size.height);
        let render_veil = |opacity: f32| {
            (opacity > 0.).then(|| div().absolute().bg(theme.bg_sidebar).opacity(opacity))
        };
        div()
            .w(px(edge.max(layout_width)))
            .h_full()
            .child(
                div()
                    .debug_selector(|| "sidebar-overlay".into())
                    .absolute()
                    .top_0()
                    .left_0()
                    .h_full()
                    .w(px(edge))
                    .bg(theme.bg_sidebar)
                    .border_r_1()
                    .border_color(theme.border_subtle),
            )
            .child(
                render_cached(sidebar.clone(), window)
                    .w(px(layout_width))
                    .h_full(),
            )
            .when(layout_width < edge, |this| {
                this.child(
                    div()
                        .absolute()
                        .top_0()
                        .h_full()
                        .left(px(layout_width - 1.))
                        .w(px(1.))
                        .bg(theme.bg_sidebar),
                )
            })
            .children(render_veil(self.nav_veil.value(now)).map(|veil| {
                veil.debug_selector(|| "sidebar-nav-veil".into())
                    .top_0()
                    .h(px(nav_height))
                    .left(px(NAV_LABEL_VEIL_LEFT))
                    .w(px(layout_width - NAV_LABEL_VEIL_LEFT))
            }))
            .children(render_veil(self.panel_veil.value(now)).map(|veil| {
                veil.debug_selector(|| "sidebar-panel-veil".into())
                    .top(px(nav_height))
                    .bottom_0()
                    .left_0()
                    .w(px(layout_width))
            }))
            .when(layout_width > edge, |this| {
                this.child(
                    div()
                        .absolute()
                        .top_0()
                        .h_full()
                        .left(px(edge))
                        .w(px(layout_width - edge))
                        .bg(theme.bg_overlay),
                )
            })
    }

    pub(super) fn set_layout(
        &mut self,
        layout: LayoutClass,
        change: Option<ClassChange>,
        cx: &mut Context<Self>,
    ) {
        if self.layout == layout {
            return;
        }
        let previous_mode = HeldMode {
            mode: self.rendered_mode(),
            width: self.layout_width(),
        };
        let was_shown = self.layout.shell() == Shell::Desktop;
        self.layout = layout;
        self.is_peeking = false;
        let motion = Motion::read(cx);
        let now = cx.background_executor().now();
        let is_hidden_by_tiny = was_shown && layout.shell() == Shell::Tiny;
        if change.is_none() || motion.duration().is_zero() || is_hidden_by_tiny {
            self.settle(now);
            self.width.jump_to(self.target_width(), now);
            self.sync_panel(cx);
            cx.notify();
            return;
        }
        let is_shown = layout.shell() == Shell::Desktop;
        if was_shown && !is_shown {
            self.hide(previous_mode, motion, now, cx);
            return;
        }
        self.is_overlaid = true;
        let target = self.target_width();
        if !was_shown {
            self.width.jump_to(0., now);
        }
        let is_rail_change =
            was_shown && previous_mode.mode.is_rail() != self.shown_mode().is_rail();
        let width_segment = match (was_shown, is_rail_change, target < self.width.value(now)) {
            (false, ..) => ENTER_WIDTH_SEGMENT,
            (_, false, _) => WIDTH_SEGMENT,
            (_, true, true) => RAIL_WIDTH_SEGMENT,
            (_, true, false) => OPEN_WIDTH_SEGMENT,
        };
        let width_timing = motion.scene_timing(width_segment, Curve::Standard);
        self.width.retarget_with(target, width_timing, now);
        match is_rail_change && motion.is_staggered() {
            true => self.hold(previous_mode, width_timing, motion, now, cx),
            false => self.release(motion, now),
        }
        self.sync_panel(cx);
        cx.notify();
    }

    pub(super) fn settle(&mut self, now: Instant) {
        self.held_mode = None;
        self._switch_task = None;
        self.is_overlaid = false;
        self.nav_veil.jump_to(0., now);
        self.panel_veil.jump_to(0., now);
    }

    fn hold(
        &mut self,
        previous_mode: HeldMode,
        width_timing: Timing,
        motion: Motion,
        now: Instant,
        cx: &mut Context<Self>,
    ) {
        let veil_timing = motion.scene_timing(VEIL_SEGMENT, Curve::Accelerate);
        let switch_delay = match previous_mode.width > self.target_width() {
            true => veil_timing.length().min(width_timing.delay),
            false => veil_timing.length(),
        };
        let veil_timing = Timing {
            duration: switch_delay.min(veil_timing.duration),
            ..veil_timing
        };
        self.held_mode = Some(previous_mode);
        self.panel_veil.retarget_with(1., veil_timing, now);
        if !previous_mode.mode.is_rail() && !self.is_compact() {
            self.nav_veil.retarget_with(1., veil_timing, now);
        }
        let shift_to_switch = |segment: Segment| {
            let timing = motion.scene_timing(segment, Curve::Decelerate);
            Timing {
                delay: timing.delay.saturating_sub(switch_delay),
                ..timing
            }
        };
        let panel_segment = match self.shown_mode().is_rail() {
            true => PANEL_REVEAL_SEGMENT,
            false => LABEL_REVEAL_SEGMENT,
        };
        let (panel_reveal, label_reveal) = (
            shift_to_switch(panel_segment),
            shift_to_switch(LABEL_REVEAL_SEGMENT),
        );
        self._switch_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(switch_delay).await;
            this.update(cx, |this, cx| {
                this.switch_mode(panel_reveal, label_reveal, cx)
            })
            .ok();
        }));
    }

    fn switch_mode(&mut self, panel_reveal: Timing, label_reveal: Timing, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.held_mode = None;
        self._switch_task = None;
        self.panel_veil.retarget_with(0., panel_reveal, now);
        self.nav_veil.jump_to(0., now);
        if !self.shown_mode().is_rail() && !self.is_compact() {
            self.nav_veil.jump_to(1., now);
            self.nav_veil.retarget_with(0., label_reveal, now);
        }
        self.sync_panel(cx);
        cx.notify();
    }

    fn release(&mut self, motion: Motion, now: Instant) {
        self.held_mode = None;
        self._switch_task = None;
        let timing = motion.scene_timing(VEIL_SEGMENT, Curve::Decelerate);
        self.nav_veil.retarget_with(0., timing, now);
        self.panel_veil.retarget_with(0., timing, now);
    }
}
