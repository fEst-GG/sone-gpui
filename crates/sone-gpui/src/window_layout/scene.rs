use std::time::Duration;

use gpui_kit::*;

use super::{AdaptiveLayout, LayoutClass, Shell};
use crate::animation::{Curve, Motion, Segment};

#[derive(Clone, Copy)]
pub struct ClassScene {
    from: LayoutClass,
    class: LayoutClass,
    from_viewport: Size<Pixels>,
    viewport: Size<Pixels>,
    motion: Motion,
    elapsed: Duration,
    veil: f32,
}

impl ClassScene {
    pub fn read(cx: &App) -> Option<Self> {
        let layout = AdaptiveLayout::try_global(cx)?.read(cx);
        let change = layout.class_change()?;
        let motion = Motion::read(cx);
        let now = cx.background_executor().now();
        let elapsed = now.saturating_duration_since(change.at);
        (elapsed < motion.duration()).then(|| Self {
            from: change.from,
            class: layout.class(),
            from_viewport: change.from_viewport,
            viewport: layout.viewport().unwrap_or(change.from_viewport),
            motion,
            elapsed,
            veil: change.compute_veil_fraction(motion, now),
        })
    }

    pub fn previous_class(&self) -> LayoutClass {
        self.from
    }

    pub fn previous_shell(&self) -> Shell {
        self.from.shell()
    }

    pub fn shell(&self) -> Shell {
        self.class.shell()
    }

    pub fn is_between(&self, first: Shell, second: Shell) -> bool {
        let shells = [self.previous_shell(), self.shell()];
        shells.contains(&first) && shells.contains(&second)
    }

    pub fn previous_viewport(&self) -> Size<Pixels> {
        self.from_viewport
    }

    pub fn fits_viewport(&self) -> bool {
        self.from_viewport.width <= self.viewport.width
            && self.from_viewport.height <= self.viewport.height
    }

    pub fn veil_fraction(&self) -> f32 {
        self.veil
    }

    pub fn compute_enter_progress(&self, segment: Segment, curve: Curve) -> f32 {
        self.motion
            .scene_timing(segment, curve)
            .progress(self.elapsed)
    }

    pub fn compute_leave_progress(&self, segment: Segment) -> f32 {
        1. - self.compute_enter_progress(segment, Curve::Accelerate)
    }
}
