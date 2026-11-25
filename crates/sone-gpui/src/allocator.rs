use std::time::Duration;

use gpui_kit::{App, BorrowAppContext, Global};

const TRIM_DELAY: Duration = Duration::from_secs(1);

#[derive(Default)]
struct TrimSchedule {
    is_pending: bool,
}

impl Global for TrimSchedule {}

#[cfg(target_env = "gnu")]
mod glibc {
    use std::ffi::c_int;

    pub const M_TRIM_THRESHOLD: c_int = -1;
    pub const M_MMAP_THRESHOLD: c_int = -3;
    pub const M_ARENA_MAX: c_int = -8;
    pub const TRIM_THRESHOLD_BYTES: c_int = 256 * 1024;
    pub const MMAP_THRESHOLD_BYTES: c_int = 1024 * 1024;
    pub const ARENA_COUNT: c_int = 8;

    extern "C" {
        pub fn mallopt(parameter: c_int, value: c_int) -> c_int;
        pub fn malloc_trim(padding: usize) -> c_int;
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

#[cfg(all(test, target_env = "gnu"))]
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
        cx.background_executor().spawn(async { trim() }).await;
    })
    .detach();
}

#[cfg(test)]
pub fn is_trim_pending(cx: &App) -> bool {
    cx.try_global::<TrimSchedule>()
        .is_some_and(|schedule| schedule.is_pending)
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::{is_trim_pending, trim_soon, TRIM_DELAY};

    #[cfg(target_env = "gnu")]
    const BLOCK_SIZE: usize = 32 * 1024;

    #[cfg(target_env = "gnu")]
    fn enter_child_process(test_name: &str) -> bool {
        const CHILD: &str = "SONE_ALLOCATOR_CHILD";
        if std::env::var_os(CHILD).is_some() {
            return true;
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("allocator::tests::{test_name}")])
            .env(CHILD, "1")
            .status()
            .unwrap();
        assert!(status.success());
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
}
