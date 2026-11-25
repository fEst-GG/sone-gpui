use std::time::{Duration, Instant};

use crate::appearance::ease_in_out;

const SCROLL_DURATION: Duration = Duration::from_millis(400);
const MANUAL_TOLERANCE: f32 = 1.;

pub struct AutoScroll {
    is_suspended: bool,
    expected_top: f32,
    animation: Option<(f32, f32, Instant)>,
}

impl AutoScroll {
    pub fn new() -> Self {
        Self {
            is_suspended: false,
            expected_top: 0.,
            animation: None,
        }
    }

    pub fn is_suspended(&self) -> bool {
        self.is_suspended
    }

    pub fn is_running(&self) -> bool {
        self.animation.is_some()
    }

    pub fn resume(&mut self, current_top: f32) {
        self.is_suspended = false;
        self.expected_top = current_top;
    }

    pub fn reset(&mut self) {
        self.is_suspended = false;
        self.expected_top = 0.;
        self.animation = None;
    }

    pub fn follow(&mut self, current_top: f32, target_top: f32, now: Instant) {
        self.animation = Some((current_top, target_top, now));
    }

    pub fn accept_resize(&mut self, current_top: f32) {
        self.expected_top = current_top;
    }

    pub fn advance(&mut self, current_top: f32, max_top: f32, now: Instant) -> Option<f32> {
        if (current_top - self.expected_top).abs() > MANUAL_TOLERANCE {
            self.is_suspended = true;
            self.animation = None;
            self.expected_top = current_top;
            return None;
        }
        let (from, target, started_at) = self.animation?;
        let elapsed = now.saturating_duration_since(started_at);
        let progress = (elapsed.as_secs_f32() / SCROLL_DURATION.as_secs_f32()).min(1.);
        let top = (from + (target - from) * ease_in_out(progress)).min(max_top);
        self.expected_top = top;
        if progress >= 1. {
            self.animation = None;
        }
        Some(top)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::AutoScroll;

    #[test]
    fn the_scroll_follows_its_animation_and_ends_on_the_target() {
        let start = Instant::now();
        let mut scroll = AutoScroll::new();
        scroll.follow(0., 100., start);
        let midway = scroll
            .advance(0., f32::INFINITY, start + Duration::from_millis(200))
            .unwrap();
        assert!(midway > 20. && midway < 80.);
        let end = scroll
            .advance(midway, f32::INFINITY, start + Duration::from_millis(500))
            .unwrap();
        assert_eq!(end, 100.);
        assert!(!scroll.is_running());
        assert!(!scroll.is_suspended());
    }

    #[test]
    fn an_offset_the_scroll_did_not_set_suspends_it_until_it_is_resumed() {
        let start = Instant::now();
        let mut scroll = AutoScroll::new();
        scroll.follow(0., 100., start);
        scroll
            .advance(0., f32::INFINITY, start + Duration::from_millis(100))
            .unwrap();
        assert!(scroll
            .advance(250., f32::INFINITY, start + Duration::from_millis(200))
            .is_none());
        assert!(scroll.is_suspended());
        assert!(!scroll.is_running());
        scroll.resume(250.);
        assert!(!scroll.is_suspended());
    }

    #[test]
    fn a_target_beyond_the_real_end_of_the_content_is_not_taken_for_a_manual_scroll() {
        let start = Instant::now();
        let mut scroll = AutoScroll::new();
        scroll.follow(0., 500., start);
        let end = start + Duration::from_millis(500);
        assert_eq!(scroll.advance(0., 300., end), Some(300.));
        assert!(scroll.advance(300., 300., end).is_none());
        assert!(!scroll.is_suspended());
    }
}
