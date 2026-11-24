use std::time::{Duration, Instant};

const REJECTION_COOLDOWN: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
pub struct SessionRetry {
    rejected_at: Option<Instant>,
}

impl SessionRetry {
    pub fn record_rejection(&mut self, now: Instant) -> bool {
        self.rejected_at
            .replace(now)
            .is_none_or(|rejected_at| now - rejected_at > REJECTION_COOLDOWN)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{SessionRetry, REJECTION_COOLDOWN};

    #[test]
    fn a_rejection_is_retried_again_only_after_the_cooldown() {
        let now = Instant::now();
        let mut retry = SessionRetry::default();
        assert!(retry.record_rejection(now));
        assert!(!retry.record_rejection(now + REJECTION_COOLDOWN / 2));
        assert!(!retry.record_rejection(now + REJECTION_COOLDOWN));
        assert!(retry.record_rejection(now + REJECTION_COOLDOWN * 3));
    }
}
