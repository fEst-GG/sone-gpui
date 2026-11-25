use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub struct Backoff {
    pub initial: Duration,
    pub max: Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Self {
            initial: Duration::from_secs(1),
            max: Duration::from_secs(60),
        }
    }
}

impl Backoff {
    pub fn delay(&self, attempt: u32, jitter_unit: f64) -> Duration {
        let grown_delay = self
            .initial
            .saturating_mul(2u32.saturating_pow(attempt.min(30)))
            .min(self.max);
        grown_delay.mul_f64(0.5 + 0.5 * jitter_unit.clamp(0., 1.))
    }
}

pub(super) fn random_unit() -> f64 {
    let word = RandomState::new().build_hasher().finish();
    (word >> 11) as f64 / (1u64 << 53) as f64
}
