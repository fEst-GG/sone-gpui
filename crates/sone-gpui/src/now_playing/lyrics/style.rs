use std::time::{Duration, Instant};

use gpui_kit::Rgba;

use crate::animation::{Curve, Motion, Timing};

pub const INACTIVE_SIZE: f32 = 20.;
pub const ACTIVE_SIZE: f32 = INACTIVE_SIZE * 1.22;
const LINE_HEIGHT_RATIO: f32 = 1.375;
pub const ROW_HEIGHT: f32 = ACTIVE_SIZE * LINE_HEIGHT_RATIO;
pub const LINE_GAP: f32 = 12. + INACTIVE_SIZE * LINE_HEIGHT_RATIO - ROW_HEIGHT;
const TRANSITION_DURATION: Duration = Duration::from_millis(500);
// gpui never evicts a glyph, and it rasterizes one for every font size it is drawn at.
const GROWTH_STEP_COUNT: f32 = 16.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub growth: f32,
    pub color: Rgba,
}

impl Look {
    pub fn size(self) -> f32 {
        let growth = (self.growth * GROWTH_STEP_COUNT).round() / GROWTH_STEP_COUNT;
        INACTIVE_SIZE + (ACTIVE_SIZE - INACTIVE_SIZE) * growth
    }

    fn blend(self, target: Self, progress: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * progress;
        Self {
            growth: mix(self.growth, target.growth),
            color: Rgba {
                r: mix(self.color.r, target.color.r),
                g: mix(self.color.g, target.color.g),
                b: mix(self.color.b, target.color.b),
                a: mix(self.color.a, target.color.a),
            },
        }
    }
}

#[derive(Clone, Copy)]
pub struct LineAnimation {
    from: Look,
    to: Look,
    started_at: Instant,
    timing: Timing,
}

impl LineAnimation {
    pub fn new(look: Look, now: Instant) -> Self {
        Self {
            from: look,
            to: look,
            started_at: now,
            timing: Motion::default().timing(TRANSITION_DURATION, Curve::Decelerate),
        }
    }

    pub fn target(&self) -> Look {
        self.to
    }

    pub fn look_at(&self, now: Instant) -> Look {
        let elapsed = now.saturating_duration_since(self.started_at);
        self.from.blend(self.to, self.timing.progress(elapsed))
    }

    pub fn is_running(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started_at) < self.timing.length()
            && self.from != self.to
    }

    #[cfg(test)]
    pub fn settle(&mut self) {
        self.from = self.to;
    }

    pub fn retarget(&mut self, to: Look, motion: Motion, now: Instant) {
        self.from = self.look_at(now);
        self.to = to;
        self.started_at = now;
        self.timing = motion.timing(TRANSITION_DURATION, Curve::Decelerate);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::time::{Duration, Instant};

    use gpui_kit::Rgba;

    use crate::animation::Motion;

    use super::{
        LineAnimation, Look, ACTIVE_SIZE, GROWTH_STEP_COUNT, INACTIVE_SIZE, TRANSITION_DURATION,
    };

    const FUTURE: Look = Look {
        growth: 0.,
        color: Rgba {
            r: 0.,
            g: 0.,
            b: 0.,
            a: 1.,
        },
    };
    const ACTIVE: Look = Look {
        growth: 1.,
        color: Rgba {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 1.,
        },
    };

    #[test]
    fn a_line_grows_and_brightens_over_half_a_second_and_a_retarget_continues_from_there() {
        let start = Instant::now();
        let mut animation = LineAnimation::new(FUTURE, start);
        animation.retarget(ACTIVE, Motion::default(), start);
        assert_eq!(animation.look_at(start).size(), INACTIVE_SIZE);
        let midway = start + Duration::from_millis(250);
        let look = animation.look_at(midway);
        assert!(look.growth > 0.5 && look.growth < 1.);
        assert!(animation.is_running(midway));
        animation.retarget(FUTURE, Motion::default(), midway);
        assert_eq!(animation.look_at(midway).growth, look.growth);
        let end = midway + Duration::from_millis(500);
        assert_eq!(animation.look_at(end), FUTURE);
        assert!(!animation.is_running(end));
        animation.retarget(ACTIVE, Motion::default(), end);
        assert_eq!(
            animation.look_at(end + Duration::from_secs(1)).size(),
            ACTIVE_SIZE
        );
    }

    #[test]
    fn an_animation_goes_through_a_fixed_set_of_sizes() {
        let start = Instant::now();
        let mut animation = LineAnimation::new(FUTURE, start);
        animation.retarget(ACTIVE, Motion::default(), start);
        let sizes: HashSet<u32> = (0..=1000)
            .map(|step| start + TRANSITION_DURATION.mul_f32(step as f32 / 1000.))
            .map(|now| animation.look_at(now).size().to_bits())
            .collect();
        assert_eq!(sizes.len(), GROWTH_STEP_COUNT as usize + 1);
    }
}
