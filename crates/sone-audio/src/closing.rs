use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub(crate) struct PipelineClosing(Arc<AtomicBool>);

impl PipelineClosing {
    pub(crate) fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub(crate) fn handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.0)
    }

    pub(crate) fn close(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub(crate) fn begin_next_pipeline(&mut self) {
        self.0 = Arc::new(AtomicBool::new(false));
    }
}

pub(crate) fn is_closing(handle: &AtomicBool) -> bool {
    handle.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::{is_closing, PipelineClosing};

    #[test]
    fn a_closed_pipeline_stays_closed_when_the_next_one_begins() {
        let mut closing = PipelineClosing::new();
        let old_pipeline = closing.handle();
        closing.close();
        closing.begin_next_pipeline();
        let new_pipeline = closing.handle();

        assert!(is_closing(&old_pipeline));
        assert!(!is_closing(&new_pipeline));
    }

    #[test]
    fn closing_the_current_pipeline_leaves_no_other_open() {
        let mut closing = PipelineClosing::new();
        let first = closing.handle();
        closing.begin_next_pipeline();
        let second = closing.handle();
        closing.close();

        assert!(!is_closing(&first));
        assert!(is_closing(&second));
    }
}
