mod curve;
#[cfg(test)]
mod tests;
mod transition;

use std::time::Duration;

use gpui_kit::*;
use tidal_client::settings::MotionSettings;

pub use curve::Curve;
pub use transition::{Timing, Transition};

pub const MAX_DURATION_MS: u32 = 500;
pub const MAX_STAGGER_PERCENT: u32 = 40;
const AUTHORED_DURATION_MS: f32 = 200.;
const AUTHORED_STAGGER_PERCENT: f32 = 25.;
const MIN_STAGGERED_DURATION: Duration = Duration::from_millis(150);
const INSTANT_DURATION: Duration = Duration::from_nanos(1);

struct GlobalMotion(MotionSettings);

impl Global for GlobalMotion {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub start: f32,
    pub end: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    settings: MotionSettings,
    is_reduced: bool,
}

impl Motion {
    pub fn read(cx: &App) -> Self {
        let settings = cx
            .try_global::<GlobalMotion>()
            .map_or_else(MotionSettings::default, |motion| motion.0);
        Self {
            settings,
            is_reduced: cx.reduce_motion(),
        }
    }

    pub fn apply(settings: MotionSettings, cx: &mut App) {
        cx.set_global(GlobalMotion(settings));
    }

    pub fn duration(&self) -> Duration {
        match self.is_reduced {
            true => Duration::ZERO,
            false => Duration::from_millis(self.settings.duration_ms.min(MAX_DURATION_MS).into()),
        }
    }

    pub fn is_staggered(&self) -> bool {
        self.duration() >= MIN_STAGGERED_DURATION && self.settings.stagger_percent > 0
    }

    pub fn scale(&self, base: Duration) -> Duration {
        base.mul_f32(self.duration().as_millis() as f32 / AUTHORED_DURATION_MS)
    }

    pub fn timing(&self, base: Duration, curve: Curve) -> Timing {
        Timing {
            delay: Duration::ZERO,
            duration: self.scale(base),
            ease: curve.ease(self.settings.character),
        }
    }

    pub fn scene_timing(&self, segment: Segment, curve: Curve) -> Timing {
        let duration = self.duration();
        let is_short = duration < MIN_STAGGERED_DURATION;
        let curve = match (is_short, curve) {
            (true, Curve::Accelerate) => Curve::Decelerate,
            _ => curve,
        };
        let length = segment.end - segment.start;
        let (start, length) = match is_short {
            true => (0., 1.),
            false => {
                let stagger = self.settings.stagger_percent.min(MAX_STAGGER_PERCENT) as f32;
                let start = segment.start * stagger / AUTHORED_STAGGER_PERCENT;
                (start.min(1. - length), length)
            }
        };
        Timing {
            delay: duration.mul_f32(start),
            duration: duration.mul_f32(length),
            ease: curve.ease(self.settings.character),
        }
    }

    pub fn exit_timing(&self, base: Duration, curve: Curve) -> Timing {
        Timing {
            ease: curve.exit_ease(self.settings.character),
            ..self.timing(base, curve)
        }
    }
}

fn settle(_: f32) -> f32 {
    1.
}

pub trait TimingExt: IntoElement + Sized + 'static {
    fn with_timing(
        self,
        id: impl Into<ElementId>,
        timing: Timing,
        animator: impl Fn(Self, f32) -> Self + 'static,
    ) -> AnyElement {
        let (duration, ease) = match timing.duration.is_zero() {
            true => (INSTANT_DURATION, settle as fn(f32) -> f32),
            false => (timing.duration, timing.ease),
        };
        self.with_animation(id, Animation::new(duration).with_easing(ease), animator)
            .into_any_element()
    }
}

impl<E: IntoElement + 'static> TimingExt for E {}

#[cfg(test)]
pub(crate) fn settle_frames(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}
