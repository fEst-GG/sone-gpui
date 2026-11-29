use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::drawer_buttons::render_drawer_button;
use super::mini_button::{render_mini_player_button, toggle_mini_player};
use super::quality_badge::QualityBadge;
use super::{open_maximized_player, PlayerBar};
use crate::animation::{Curve, Motion, Segment, Transition};
use crate::appearance::DerivedTheme;
use crate::icon_button::IconButton;
use crate::now_playing::{DrawerTab, PLAYER_BAR_HEIGHT};
use crate::pages::measure::MeasuredWidth;
use crate::window_layout::ClassChange;

const LEAVE_SEGMENT: Segment = Segment {
    start: 0.,
    end: 0.35,
};
const ENTER_SEGMENT: Segment = Segment {
    start: 0.25,
    end: 0.6,
};
const SHRINK_SEGMENT: Segment = Segment {
    start: 0.35,
    end: 0.6,
};
const GROW_SEGMENT: Segment = Segment {
    start: 0.,
    end: 0.35,
};
const WIDE_BAR_PADDING: f32 = 16.;
const COMPACT_BAR_PADDING: f32 = 8.;
const WIDE_GAP: f32 = 16.;
const COMPACT_GAP: f32 = 8.;
const UNUSED_DURATION: Duration = Duration::ZERO;

pub(super) struct SecondarySlot {
    is_compact: bool,
    wide_opacity: Transition,
    compact_opacity: Transition,
    resize_progress: Transition,
    start_width: f32,
    wide_width: MeasuredWidth,
    compact_width: MeasuredWidth,
}

impl SecondarySlot {
    pub fn new(is_compact: bool) -> Self {
        let make_opacity = |is_shown: bool| {
            Transition::new(
                f32::from(u8::from(is_shown)),
                UNUSED_DURATION,
                Curve::Linear,
            )
        };
        Self {
            is_compact,
            wide_opacity: make_opacity(!is_compact),
            compact_opacity: make_opacity(is_compact),
            resize_progress: Transition::new(1., UNUSED_DURATION, Curve::Linear),
            start_width: 0.,
            wide_width: MeasuredWidth::default(),
            compact_width: MeasuredWidth::default(),
        }
    }

    pub fn follow(
        &mut self,
        is_compact: bool,
        change: Option<ClassChange>,
        motion: Motion,
        now: Instant,
    ) {
        if self.is_compact == is_compact {
            return;
        }
        let start_width = self.measure_width(now);
        self.is_compact = is_compact;
        let (leaving_opacity, entering_opacity) = match is_compact {
            true => (&mut self.wide_opacity, &mut self.compact_opacity),
            false => (&mut self.compact_opacity, &mut self.wide_opacity),
        };
        if change.is_none() || motion.duration().is_zero() {
            leaving_opacity.jump_to(0., now);
            entering_opacity.jump_to(1., now);
            self.resize_progress.jump_to(1., now);
            return;
        }
        leaving_opacity.retarget_with(
            0.,
            motion.scene_timing(LEAVE_SEGMENT, Curve::Accelerate),
            now,
        );
        entering_opacity.retarget_with(
            1.,
            motion.scene_timing(ENTER_SEGMENT, Curve::Decelerate),
            now,
        );
        self.start_width = start_width.unwrap_or_default();
        self.resize_progress.jump_to(0., now);
        let resize_segment = match is_compact {
            true => SHRINK_SEGMENT,
            false => GROW_SEGMENT,
        };
        let resize_timing = motion.scene_timing(resize_segment, Curve::Standard);
        self.resize_progress.retarget_with(1., resize_timing, now);
    }

    pub fn is_running(&self, now: Instant) -> bool {
        [
            &self.wide_opacity,
            &self.compact_opacity,
            &self.resize_progress,
        ]
        .iter()
        .any(|transition| transition.is_running(now))
    }

    pub fn compute_bar_padding(&self, now: Instant) -> f32 {
        let (from, to) = match self.is_compact {
            true => (WIDE_BAR_PADDING, COMPACT_BAR_PADDING),
            false => (COMPACT_BAR_PADDING, WIDE_BAR_PADDING),
        };
        match self.resize_progress.is_running(now) {
            true => from + (to - from) * self.resize_progress.value(now),
            false => to,
        }
    }

    fn measure_width(&self, now: Instant) -> Option<f32> {
        let current_width = match self.is_compact {
            true => self.compact_width.get(),
            false => self.wide_width.get(),
        };
        if !self.is_running(now) {
            return current_width;
        }
        let progress = self.resize_progress.value(now);
        Some(
            self.start_width
                + (current_width.unwrap_or(self.start_width) - self.start_width) * progress,
        )
    }
}

impl PlayerBar {
    pub(super) fn render_secondary_slot(
        &self,
        overflow_badge: Option<&QualityBadge>,
        has_track: bool,
        is_mini_player_open: bool,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let slot = &self.secondary;
        let now = cx.background_executor().now();
        if !slot.is_running(now) {
            let (cluster, width) = match slot.is_compact {
                true => (
                    self.render_compact_cluster(
                        overflow_badge,
                        has_track,
                        is_mini_player_open,
                        theme,
                        cx,
                    ),
                    &slot.compact_width,
                ),
                false => (
                    self.render_wide_cluster(has_track, is_mini_player_open, cx),
                    &slot.wide_width,
                ),
            };
            return cluster.relative().child(width.probe()).into_any_element();
        }
        window.request_animation_frame();
        let place = |cluster: Div, width: &MeasuredWidth, opacity: &Transition| {
            let is_leaving = opacity.target() == 0.;
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .flex()
                .items_center()
                .opacity(opacity.value(now))
                .child(cluster.relative().child(width.probe()))
                .when(is_leaving, |this| {
                    this.child(div().absolute().inset_0().occlude())
                })
        };
        let compact_cluster =
            self.render_compact_cluster(overflow_badge, has_track, is_mini_player_open, theme, cx);
        let (wide_cluster, compact_cluster) = (
            place(
                self.render_wide_cluster(has_track, is_mini_player_open, cx),
                &slot.wide_width,
                &slot.wide_opacity,
            ),
            place(compact_cluster, &slot.compact_width, &slot.compact_opacity),
        );
        let (leaving_cluster, entering_cluster) = match slot.is_compact {
            true => (wide_cluster, compact_cluster),
            false => (compact_cluster, wide_cluster),
        };
        div()
            .debug_selector(|| "player-secondary-slot".into())
            .relative()
            .flex_shrink_0()
            .overflow_hidden()
            .h(px(PLAYER_BAR_HEIGHT))
            .w(px(slot.measure_width(now).unwrap_or_default()))
            .child(leaving_cluster)
            .child(entering_cluster)
            .into_any_element()
    }

    fn render_wide_cluster(
        &self,
        has_track: bool,
        is_mini_player_open: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .debug_selector(|| "player-wide-cluster".into())
            .flex()
            .items_center()
            .flex_shrink_0()
            .pl(px(WIDE_GAP))
            .gap(px(WIDE_GAP))
            .child(render_drawer_button(DrawerTab::Lyrics, "Lyrics", cx))
            .child(self.volume_slider.clone())
            .child(render_drawer_button(DrawerTab::Queue, "Play queue", cx))
            .when(has_track, |this| {
                this.child(
                    render_mini_player_button(is_mini_player_open)
                        .on_click(|_, _, cx| toggle_mini_player(cx)),
                )
                .child(
                    IconButton::new("maximize", "icons/maximize-2.svg")
                        .tooltip("Fullscreen player")
                        .on_click(|_, _, cx| open_maximized_player(cx)),
                )
            })
    }

    fn render_compact_cluster(
        &self,
        overflow_badge: Option<&QualityBadge>,
        has_track: bool,
        is_mini_player_open: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .debug_selector(|| "player-compact-cluster".into())
            .flex()
            .items_center()
            .flex_shrink_0()
            .pl(px(COMPACT_GAP))
            .gap(px(COMPACT_GAP))
            .child(self.compact_volume_slider.clone())
            .child(self.render_overflow_menu(
                overflow_badge,
                has_track,
                is_mini_player_open,
                theme,
                cx,
            ))
    }
}
