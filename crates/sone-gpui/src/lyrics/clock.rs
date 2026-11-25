use std::time::Instant;

pub struct PositionClock {
    anchor_secs: f32,
    anchored_at: Instant,
    last_polled_secs: f32,
    is_running: bool,
}

impl PositionClock {
    pub fn new(polled_secs: f32, is_running: bool, now: Instant) -> Self {
        Self {
            anchor_secs: polled_secs,
            anchored_at: now,
            last_polled_secs: polled_secs,
            is_running,
        }
    }

    pub fn position_secs(&self, now: Instant) -> f32 {
        match self.is_running {
            true => {
                self.anchor_secs
                    + now
                        .saturating_duration_since(self.anchored_at)
                        .as_secs_f32()
            }
            false => self.anchor_secs,
        }
    }

    pub fn sync(&mut self, polled_secs: f32, is_running: bool, now: Instant) {
        if is_running != self.is_running {
            self.anchor_secs = self.position_secs(now);
            self.anchored_at = now;
            self.is_running = is_running;
        }
        if polled_secs != self.last_polled_secs {
            self.last_polled_secs = polled_secs;
            self.reanchor(polled_secs, now);
        }
    }

    pub fn reanchor(&mut self, position_secs: f32, now: Instant) {
        self.anchor_secs = position_secs;
        self.anchored_at = now;
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::PositionClock;

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn a_running_clock_advances_between_polls_and_follows_the_next_poll() {
        let start = Instant::now();
        let mut clock = PositionClock::new(10., true, start);
        assert!((clock.position_secs(after(start, 300)) - 10.3).abs() < 0.001);
        clock.sync(10.5, true, after(start, 500));
        assert!((clock.position_secs(after(start, 650)) - 10.65).abs() < 0.001);
        clock.sync(10.9, true, after(start, 1000));
        assert!((clock.position_secs(after(start, 1000)) - 10.9).abs() < 0.001);
    }

    #[test]
    fn a_paused_clock_stays_where_the_extrapolation_stopped_and_resumes_from_there() {
        let start = Instant::now();
        let mut clock = PositionClock::new(10., true, start);
        clock.sync(10., false, after(start, 400));
        assert!((clock.position_secs(after(start, 5000)) - 10.4).abs() < 0.001);
        clock.sync(10., true, after(start, 5000));
        assert!((clock.position_secs(after(start, 5200)) - 10.6).abs() < 0.001);
    }

    #[test]
    fn a_stopped_clock_is_moved_only_by_a_changed_poll() {
        let start = Instant::now();
        let mut clock = PositionClock::new(0., false, start);
        assert_eq!(clock.position_secs(after(start, 1000)), 0.);
        clock.sync(42., false, after(start, 1000));
        assert_eq!(clock.position_secs(after(start, 2000)), 42.);
    }

    #[test]
    fn a_reanchor_moves_the_clock_at_once() {
        let start = Instant::now();
        let mut clock = PositionClock::new(50., true, start);
        clock.reanchor(5., after(start, 100));
        assert!((clock.position_secs(after(start, 200)) - 5.1).abs() < 0.001);
    }
}
