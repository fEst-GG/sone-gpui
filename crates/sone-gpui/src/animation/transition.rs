use std::time::{Duration, Instant};

use super::{Curve, Motion};

#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub delay: Duration,
    pub duration: Duration,
    pub ease: fn(f32) -> f32,
}

impl Timing {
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
    started_at: Instant,
    timing: Timing,
    base_duration: Duration,
    curve: Curve,
}

impl Transition {
    pub fn new(value: f32, base_duration: Duration, curve: Curve) -> Self {
        Self {
            from: value,
            to: value,
            started_at: Instant::now(),
            timing: Timing {
                delay: Duration::ZERO,
                duration: base_duration,
                ease: curve.ease(Default::default()),
            },
            base_duration,
            curve,
        }
    }

    pub fn value(&self, now: Instant) -> f32 {
        let progress = self
            .timing
            .progress(now.saturating_duration_since(self.started_at));
        self.from + (self.to - self.from) * progress
    }

    #[cfg(test)]
    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn is_running(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started_at) < self.timing.length()
            && self.from != self.to
    }

    pub fn retarget(&mut self, to: f32, motion: Motion, now: Instant) {
        let timing = match to < self.value(now) {
            true => motion.exit_timing(self.base_duration, self.curve),
            false => motion.timing(self.base_duration, self.curve),
        };
        self.start(to, timing, now);
    }

    fn start(&mut self, to: f32, timing: Timing, now: Instant) {
        self.from = self.value(now);
        self.to = to;
        self.started_at = now;
        self.timing = timing;
    }
}
