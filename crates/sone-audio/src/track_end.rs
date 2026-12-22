use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

// The first to claim a generation owns how that playthrough ends: the
// exclusive writer's `track-finished`, the bus's `audio-error`, a writer
// fault, or a restart on another output. A seek starts a new generation, so a
// track sought back from its end can finish again.
#[derive(Clone, Default)]
pub(crate) struct TrackEndClaim(Arc<AtomicU64>);

impl TrackEndClaim {
    pub(crate) fn try_claim(&self, generation: u64) -> bool {
        self.0.fetch_max(generation + 1, Ordering::AcqRel) <= generation
    }
}

pub(crate) enum TrackEnding {
    Finished,
    EndedEarly(String),
    Failed,
}

#[cfg(test)]
mod tests {
    use super::TrackEndClaim;

    #[test]
    fn each_generation_is_claimed_once_and_older_ones_never() {
        let claim = TrackEndClaim::default();
        let shared_claim = claim.clone();

        assert!(claim.try_claim(0));
        assert!(!shared_claim.try_claim(0));
        assert!(shared_claim.try_claim(2));
        assert!(!claim.try_claim(2));
        assert!(!claim.try_claim(1));
        assert!(claim.try_claim(3));
    }
}
