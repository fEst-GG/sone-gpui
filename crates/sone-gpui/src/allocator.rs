use std::time::Duration;

use gpui_kit::{App, BackgroundExecutor, BorrowAppContext, Global, Task};

const TRIM_DELAY: Duration = Duration::from_secs(1);
const MIN_CHECK_DELAY: Duration = Duration::from_secs(5);
const MAX_CHECK_DELAY: Duration = Duration::from_secs(30);
const TRIM_GROWTH_BYTES: i64 = 2 * 1024 * 1024;

#[derive(Default)]
struct TrimSchedule {
    is_pending: bool,
    monitor: Option<Task<()>>,
}

impl Global for TrimSchedule {}

struct TrimPolicy {
    lowest_unused_bytes: i64,
    check_delay: Duration,
}

impl TrimPolicy {
    fn new(unused_bytes: i64) -> Self {
        Self {
            lowest_unused_bytes: unused_bytes,
            check_delay: MIN_CHECK_DELAY,
        }
    }

    fn record_check(&mut self, unused_bytes: i64) {
        self.lowest_unused_bytes = self.lowest_unused_bytes.min(unused_bytes);
        self.check_delay = (self.check_delay * 2).min(MAX_CHECK_DELAY);
    }

    fn record_trim(&mut self, unused_bytes: i64) {
        self.lowest_unused_bytes = unused_bytes;
    }

    fn is_trim_due(&self, unused_bytes: i64) -> bool {
        unused_bytes - self.lowest_unused_bytes > TRIM_GROWTH_BYTES
    }
}

#[cfg(target_env = "gnu")]
mod glibc {
    use std::ffi::c_int;

    pub const M_TRIM_THRESHOLD: c_int = -1;
    pub const M_MMAP_THRESHOLD: c_int = -3;
    pub const M_ARENA_MAX: c_int = -8;
    pub const TRIM_THRESHOLD_BYTES: c_int = 256 * 1024;
    pub const MMAP_THRESHOLD_BYTES: c_int = 1024 * 1024;
    pub const ARENA_COUNT: c_int = 8;

    #[allow(dead_code)]
    #[repr(C)]
    pub struct MallocInfo {
        pub arena: usize,
        pub ordblks: usize,
        pub smblks: usize,
        pub hblks: usize,
        pub hblkhd: usize,
        pub usmblks: usize,
        pub fsmblks: usize,
        pub uordblks: usize,
        pub fordblks: usize,
        pub keepcost: usize,
    }

    extern "C" {
        pub fn mallopt(parameter: c_int, value: c_int) -> c_int;
        pub fn malloc_trim(padding: usize) -> c_int;
        pub fn mallinfo2() -> MallocInfo;
    }
}

// malloc_trim leaves the free end of every arena but the main one. That end is returned only when a
// free raises it above the trim threshold, which glibc grows up to 64 MB together with the mmap
// threshold until one of them is set.
pub fn configure() {
    #[cfg(target_env = "gnu")]
    unsafe {
        glibc::mallopt(glibc::M_ARENA_MAX, glibc::ARENA_COUNT);
        glibc::mallopt(glibc::M_TRIM_THRESHOLD, glibc::TRIM_THRESHOLD_BYTES);
        glibc::mallopt(glibc::M_MMAP_THRESHOLD, glibc::MMAP_THRESHOLD_BYTES);
    }
}

fn trim() {
    #[cfg(target_env = "gnu")]
    unsafe {
        glibc::malloc_trim(0);
    }
}

// The free bytes mallinfo2 counts include the ones already returned to the system.
#[cfg(target_env = "gnu")]
fn read_unused_anonymous_bytes() -> Option<i64> {
    let info = unsafe { glibc::mallinfo2() };
    Some(read_anonymous_bytes()? - (info.uordblks + info.hblkhd) as i64)
}

#[cfg(not(target_env = "gnu"))]
fn read_unused_anonymous_bytes() -> Option<i64> {
    None
}

#[cfg(target_env = "gnu")]
fn read_anonymous_bytes() -> Option<i64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let read_kilobytes = |name: &str| -> Option<i64> {
        let value = status.lines().find_map(|line| line.strip_prefix(name))?;
        value.trim().strip_suffix(" kB")?.parse().ok()
    };
    Some((read_kilobytes("RssAnon:")? + read_kilobytes("VmSwap:")?) * 1024)
}

pub fn trim_soon(cx: &mut App) {
    let schedule = cx.default_global::<TrimSchedule>();
    if std::mem::replace(&mut schedule.is_pending, true) {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(TRIM_DELAY).await;
        cx.update(|cx| {
            cx.update_global(|schedule: &mut TrimSchedule, _| schedule.is_pending = false)
        });
        let unused_bytes = cx
            .background_executor()
            .spawn(async {
                trim();
                read_unused_anonymous_bytes()
            })
            .await;
        let Some(unused_bytes) = unused_bytes else {
            return;
        };
        cx.update(|cx| {
            let executor = cx.background_executor().clone();
            let monitor = cx
                .background_executor()
                .spawn(keep_trimmed(unused_bytes, executor));
            cx.update_global(|schedule: &mut TrimSchedule, _| schedule.monitor = Some(monitor));
        });
    })
    .detach();
}

async fn keep_trimmed(unused_bytes: i64, executor: BackgroundExecutor) {
    let mut policy = TrimPolicy::new(unused_bytes);
    loop {
        executor.timer(policy.check_delay).await;
        let Some(unused_bytes) = read_unused_anonymous_bytes() else {
            return;
        };
        policy.record_check(unused_bytes);
        if policy.is_trim_due(unused_bytes) {
            trim();
            policy.record_trim(read_unused_anonymous_bytes().unwrap_or(unused_bytes));
        }
    }
}

#[cfg(test)]
pub fn is_trim_pending(cx: &App) -> bool {
    cx.try_global::<TrimSchedule>()
        .is_some_and(|schedule| schedule.is_pending)
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::{
        is_trim_pending, trim_soon, TrimPolicy, MAX_CHECK_DELAY, MIN_CHECK_DELAY, TRIM_DELAY,
        TRIM_GROWTH_BYTES,
    };

    #[cfg(target_env = "gnu")]
    const BLOCK_SIZE: usize = 32 * 1024;

    #[cfg(target_env = "gnu")]
    fn enter_child_process(test_name: &str) -> bool {
        const CHILD: &str = "SONE_ALLOCATOR_CHILD";
        if std::env::var_os(CHILD).is_some() {
            return true;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("allocator::tests::{test_name}")])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let summary = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{output:?}");
        assert!(summary.contains("1 passed"), "{summary}");
        false
    }

    #[gpui_kit::test]
    fn the_trim_runs_once_the_delay_is_over_and_can_be_asked_for_again(cx: &mut TestAppContext) {
        for _ in 0..2 {
            cx.update(trim_soon);
            assert!(cx.update(|cx| is_trim_pending(cx)));

            cx.executor().advance_clock(TRIM_DELAY);
            cx.run_until_parked();

            assert!(!cx.update(|cx| is_trim_pending(cx)));
        }
    }

    #[cfg(target_env = "gnu")]
    #[test]
    fn the_free_end_of_an_arena_is_returned_without_a_trim() {
        const LARGE_BLOCK_SIZE: usize = 16 * 1024 * 1024;
        const BLOCK_COUNT: usize = 256;

        if !enter_child_process("the_free_end_of_an_arena_is_returned_without_a_trim") {
            return;
        }
        super::configure();
        drop(vec![1u8; LARGE_BLOCK_SIZE]);
        let returned_bytes = std::thread::spawn(|| {
            let blocks: Vec<_> = (0..BLOCK_COUNT).map(|_| vec![1u8; BLOCK_SIZE]).collect();
            let anonymous_bytes = super::read_anonymous_bytes().unwrap();
            drop(blocks);
            anonymous_bytes - super::read_anonymous_bytes().unwrap()
        })
        .join()
        .unwrap();
        assert!(returned_bytes > (BLOCK_SIZE * BLOCK_COUNT / 2) as i64);
    }

    #[cfg(target_env = "gnu")]
    #[gpui_kit::test]
    fn memory_freed_after_the_trim_is_returned_by_the_next_check(cx: &mut TestAppContext) {
        use super::read_unused_anonymous_bytes;

        const BLOCK_COUNT: usize = 1024;
        const KEPT_INTERVAL: usize = 8;

        if !enter_child_process("memory_freed_after_the_trim_is_returned_by_the_next_check") {
            return;
        }
        super::configure();
        cx.update(trim_soon);
        cx.executor().advance_clock(TRIM_DELAY);
        cx.run_until_parked();
        let unused_bytes_after_trim = read_unused_anonymous_bytes().unwrap();
        let blocks: Vec<_> = (0..BLOCK_COUNT).map(|_| vec![1u8; BLOCK_SIZE]).collect();
        let _kept_blocks: Vec<_> = blocks.into_iter().step_by(KEPT_INTERVAL).collect();
        let is_grown = || {
            read_unused_anonymous_bytes().unwrap() - unused_bytes_after_trim
                > (BLOCK_SIZE * BLOCK_COUNT / 2) as i64
        };
        assert!(is_grown());

        cx.executor().advance_clock(MIN_CHECK_DELAY);
        cx.run_until_parked();

        assert!(!is_grown());
    }

    #[test]
    fn a_trim_is_due_once_the_unused_bytes_grew_over_their_lowest_since_the_last_trim() {
        let mut policy = TrimPolicy::new(100);
        assert!(!policy.is_trim_due(100 + TRIM_GROWTH_BYTES));

        policy.record_check(50);
        assert!(!policy.is_trim_due(50 + TRIM_GROWTH_BYTES));
        assert!(policy.is_trim_due(51 + TRIM_GROWTH_BYTES));

        policy.record_trim(51);
        assert!(!policy.is_trim_due(51 + TRIM_GROWTH_BYTES));
    }

    #[test]
    fn the_checks_get_rarer_the_longer_no_trim_is_asked_for() {
        let mut policy = TrimPolicy::new(100);
        assert_eq!(policy.check_delay, MIN_CHECK_DELAY);

        policy.record_check(100);
        assert_eq!(policy.check_delay, MIN_CHECK_DELAY * 2);

        for _ in 0..100 {
            policy.record_check(100);
        }
        assert_eq!(policy.check_delay, MAX_CHECK_DELAY);
    }
}
