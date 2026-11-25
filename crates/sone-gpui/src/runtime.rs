use std::io;

use tokio::runtime::{Builder, Runtime};

const WORKER_COUNT: usize = 4;
const MAX_BLOCKING_THREADS: usize = 16;

pub fn build_runtime() -> io::Result<Runtime> {
    Builder::new_multi_thread()
        .worker_threads(WORKER_COUNT)
        .max_blocking_threads(MAX_BLOCKING_THREADS)
        .enable_all()
        .build()
}

#[cfg(test)]
mod tests {
    use super::{build_runtime, WORKER_COUNT};

    #[test]
    fn the_runtime_has_a_fixed_number_of_workers() {
        let runtime = build_runtime().unwrap();
        assert_eq!(runtime.metrics().num_workers(), WORKER_COUNT);
    }
}
