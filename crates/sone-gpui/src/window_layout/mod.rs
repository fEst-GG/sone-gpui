use std::time::Instant;

use gpui_kit::*;

use crate::animation::{Curve, Motion, Segment};

const WIDE_MIN_WIDTH: f32 = 1100.;
const NARROW_MIN_WIDTH: f32 = 900.;
const RAIL_MIN_WIDTH: f32 = 760.;
const MOBILE_MIN_WIDTH: f32 = 400.;
const MOBILE_MIN_HEIGHT: f32 = 360.;
const TALL_MIN_HEIGHT: f32 = 760.;
const ROOMY_MIN_HEIGHT: f32 = 560.;
const HYSTERESIS_MARGIN: f32 = 24.;
const VEIL_SEGMENT: Segment = Segment {
    start: 0.3,
    end: 1.,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LayoutClass {
    Tiny,
    Mobile,
    Rail,
    Narrow,
    Wide,
}

impl LayoutClass {
    pub fn uses_mobile_shell(self) -> bool {
        matches!(self, Self::Mobile)
    }

    fn min_size(self) -> Size<f32> {
        match self {
            Self::Wide => size(WIDE_MIN_WIDTH, MOBILE_MIN_HEIGHT),
            Self::Narrow => size(NARROW_MIN_WIDTH, MOBILE_MIN_HEIGHT),
            Self::Rail => size(RAIL_MIN_WIDTH, MOBILE_MIN_HEIGHT),
            Self::Mobile => size(MOBILE_MIN_WIDTH, MOBILE_MIN_HEIGHT),
            Self::Tiny => size(0., 0.),
        }
    }

    fn select(viewport: Size<f32>, previous_class: Option<Self>) -> Self {
        let previous_min = previous_class.map(Self::min_size);
        let add_margin = |min: f32, previous_min: Option<f32>| match previous_min {
            Some(previous_min) if previous_min < min => min + HYSTERESIS_MARGIN,
            _ => min,
        };
        [Self::Wide, Self::Narrow, Self::Rail, Self::Mobile]
            .into_iter()
            .find(|class| {
                let min = class.min_size();
                let min_width = add_margin(min.width, previous_min.map(|min| min.width));
                let min_height = add_margin(min.height, previous_min.map(|min| min.height));
                viewport.width >= min_width && viewport.height >= min_height
            })
            .unwrap_or(Self::Tiny)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeClass {
    pub layout: LayoutClass,
    pub is_short: bool,
    pub is_cramped: bool,
}

impl SizeClass {
    pub fn select(viewport: Size<Pixels>, previous_class: Option<Self>) -> Self {
        let viewport = size(f32::from(viewport.width), f32::from(viewport.height));
        let tall_min_height = match previous_class {
            Some(previous_class) if previous_class.is_short => TALL_MIN_HEIGHT + HYSTERESIS_MARGIN,
            _ => TALL_MIN_HEIGHT,
        };
        let roomy_min_height = match previous_class {
            Some(previous_class) if previous_class.is_cramped => {
                ROOMY_MIN_HEIGHT + HYSTERESIS_MARGIN
            }
            _ => ROOMY_MIN_HEIGHT,
        };
        Self {
            layout: LayoutClass::select(viewport, previous_class.map(|class| class.layout)),
            is_short: viewport.height < tall_min_height,
            is_cramped: viewport.height < roomy_min_height,
        }
    }
}

struct GlobalAdaptiveLayout(Entity<AdaptiveLayout>);

impl Global for GlobalAdaptiveLayout {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClassChange {
    pub from: LayoutClass,
    pub at: Instant,
    veil_start: f32,
}

impl ClassChange {
    pub fn compute_veil_fraction(&self, motion: Motion, now: Instant) -> f32 {
        let timing = motion.scene_timing(VEIL_SEGMENT, Curve::Decelerate);
        let elapsed = now.saturating_duration_since(self.at);
        self.veil_start * (1. - timing.progress(elapsed))
    }
}

#[derive(Default)]
pub struct AdaptiveLayout {
    size_class: Option<SizeClass>,
    viewport: Option<Size<Pixels>>,
    class_change: Option<ClassChange>,
}

impl AdaptiveLayout {
    pub fn global(cx: &mut App) -> Entity<Self> {
        if let Some(layout) = Self::try_global(cx) {
            return layout;
        }
        let layout = cx.new(|_| Self::default());
        cx.set_global(GlobalAdaptiveLayout(layout.clone()));
        layout
    }

    pub fn try_global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalAdaptiveLayout>()
            .map(|global| global.0.clone())
    }

    pub fn uses_mobile_shell(cx: &App) -> bool {
        Self::try_global(cx).is_some_and(|layout| layout.read(cx).class().uses_mobile_shell())
    }

    pub fn class(&self) -> LayoutClass {
        self.size_class
            .map_or(LayoutClass::Wide, |size_class| size_class.layout)
    }

    pub fn is_short(&self) -> bool {
        self.size_class
            .is_some_and(|size_class| size_class.is_short)
    }

    pub fn is_cramped(&self) -> bool {
        self.size_class
            .is_some_and(|size_class| size_class.is_cramped)
    }

    pub fn class_change(&self) -> Option<ClassChange> {
        self.class_change
    }

    pub fn apply_viewport_size(&mut self, viewport: Size<Pixels>, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.viewport = Some(viewport);
        let size_class = SizeClass::select(viewport, self.size_class);
        if self.size_class == Some(size_class) {
            return;
        }
        if let Some(previous_class) = self
            .size_class
            .filter(|previous_class| previous_class.layout != size_class.layout)
        {
            let motion = Motion::read(cx);
            let remaining = self
                .class_change
                .map_or(0., |change| change.compute_veil_fraction(motion, now));
            self.class_change = Some(ClassChange {
                from: previous_class.layout,
                at: now,
                veil_start: if remaining > 0. { remaining } else { 1. },
            });
        }
        self.size_class = Some(size_class);
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
