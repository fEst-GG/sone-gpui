use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub struct Transition {
    from: f32,
    to: f32,
    started_at: Instant,
    duration: Duration,
    ease: fn(f32) -> f32,
}

impl Transition {
    pub fn new(value: f32, duration: Duration, ease: fn(f32) -> f32) -> Self {
        Self {
            from: value,
            to: value,
            started_at: Instant::now(),
            duration,
            ease,
        }
    }

    pub fn value(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.started_at);
        let progress = (elapsed.as_secs_f32() / self.duration.as_secs_f32()).min(1.);
        self.from + (self.to - self.from) * (self.ease)(progress)
    }

    #[cfg(test)]
    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn is_running(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started_at) < self.duration && self.from != self.to
    }

    pub fn retarget(&mut self, to: f32, now: Instant) {
        self.from = self.value(now);
        self.to = to;
        self.started_at = now;
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::Transition;

    fn linear(progress: f32) -> f32 {
        progress
    }

    #[test]
    fn a_retarget_continues_from_the_value_reached() {
        let start = Instant::now();
        let mut transition = Transition::new(0., Duration::from_millis(100), linear);
        transition.retarget(1., start);
        assert_eq!(transition.value(start), 0.);
        let midpoint = start + Duration::from_millis(50);
        assert!((transition.value(midpoint) - 0.5).abs() < 0.001);
        transition.retarget(0., midpoint);
        assert!((transition.value(midpoint) - 0.5).abs() < 0.001);
        assert_eq!(transition.value(midpoint + Duration::from_millis(100)), 0.);
        assert!(transition.is_running(midpoint + Duration::from_millis(10)));
        assert!(!transition.is_running(midpoint + Duration::from_millis(100)));
    }
}
