use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub(crate) struct PipelineCloseFlag(Arc<AtomicBool>);

impl PipelineCloseFlag {
    pub(crate) fn close(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Clone, Default)]
pub(crate) struct CurrentCloseFlag(Arc<Mutex<PipelineCloseFlag>>);

impl CurrentCloseFlag {
    pub(crate) fn flag(&self) -> PipelineCloseFlag {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(crate) fn close(&self) {
        self.flag().close();
    }

    pub(crate) fn begin_next_pipeline(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = PipelineCloseFlag::default();
    }
}

#[cfg(test)]
mod tests {
    use super::CurrentCloseFlag;

    #[test]
    fn a_closed_pipeline_stays_closed_when_the_next_one_begins() {
        let current_flag = CurrentCloseFlag::default();
        let old_flag = current_flag.flag();
        current_flag.close();
        current_flag.begin_next_pipeline();

        assert!(old_flag.is_closed());
        assert!(!current_flag.flag().is_closed());
    }

    #[test]
    fn a_shared_handle_closes_the_pipeline_that_is_current() {
        let current_flag = CurrentCloseFlag::default();
        let writer_flag = current_flag.clone();
        let old_flag = current_flag.flag();
        current_flag.begin_next_pipeline();
        writer_flag.close();

        assert!(!old_flag.is_closed());
        assert!(current_flag.flag().is_closed());
    }
}
