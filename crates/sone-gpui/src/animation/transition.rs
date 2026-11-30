use std::time::{Duration, Instant};

use super::{Curve, Motion};

#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub delay: Duration,
    pub duration: Duration,
    pub ease: fn(f32) -> f32,
}

impl Timing {
    fn scale(self, ratio: f32) -> Self {
        Self {
            delay: self.delay.mul_f32(ratio),
            duration: self.duration.mul_f32(ratio),
            ease: self.ease,
        }
    }

    pub fn length(&self) -> Duration {
        self.delay + self.duration
    }

    pub fn progress(&self, elapsed: Duration) -> f32 {
        let elapsed = elapsed.saturating_sub(self.delay);
        let progress = match self.duration.is_zero() {
            true => 1.,
            false => (elapsed.as_secs_f32() / self.duration.as_secs_f32()).min(1.),
        };
        (self.ease)(progress)
    }
}

#[derive(Clone, Copy)]
pub struct Transition {
    from: f32,
    to: f32,
    started_at: Option<Instant>,
    timing: Timing,
    base_duration: Duration,
    curve: Curve,
}

impl Transition {
    pub fn new(value: f32, base_duration: Duration, curve: Curve) -> Self {
        Self {
            from: value,
            to: value,
            started_at: None,
            timing: Timing {
                delay: Duration::ZERO,
                duration: base_duration,
                ease: curve.ease(Default::default()),
            },
            base_duration,
            curve,
        }
    }

    fn elapsed(&self, now: Instant) -> Duration {
        self.started_at.map_or(self.timing.length(), |started_at| {
            now.saturating_duration_since(started_at)
        })
    }

    pub fn value(&self, now: Instant) -> f32 {
        let progress = self.timing.progress(self.elapsed(now));
        self.from + (self.to - self.from) * progress
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn is_running(&self, now: Instant) -> bool {
        self.elapsed(now) < self.timing.length() && self.from != self.to
    }

    pub fn retarget(&mut self, to: f32, motion: Motion, now: Instant) {
        let timing = match to < self.value(now) {
            true => motion.exit_timing(self.base_duration, self.curve),
            false => motion.timing(self.base_duration, self.curve),
        };
        self.start(to, timing, now);
    }

    pub fn retarget_with(&mut self, to: f32, timing: Timing, now: Instant) {
        let distance = (to - self.value(now)).abs();
        let path = match self.is_running(now) {
            true => (to - self.from).abs().max((to - self.to).abs()),
            false => distance,
        };
        let ratio = match path > 0. {
            true => distance / path,
            false => 0.,
        };
        self.start(to, timing.scale(ratio), now);
    }

    pub fn jump_to(&mut self, value: f32, now: Instant) {
        self.from = value;
        self.to = value;
        self.started_at = Some(now);
    }

    fn start(&mut self, to: f32, timing: Timing, now: Instant) {
        self.from = self.value(now);
        self.to = to;
        self.started_at = Some(now);
        self.timing = timing;
    }
}
