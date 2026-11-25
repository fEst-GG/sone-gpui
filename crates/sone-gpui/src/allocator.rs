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

    pub const M_ARENA_MAX: c_int = -8;
    pub const ARENA_COUNT: c_int = 8;

    extern "C" {
        pub fn mallopt(parameter: c_int, value: c_int) -> c_int;
        pub fn malloc_trim(padding: usize) -> c_int;
    }
}

pub fn limit_arenas() {
    #[cfg(target_env = "gnu")]
    unsafe {
        glibc::mallopt(glibc::M_ARENA_MAX, glibc::ARENA_COUNT);
    }
}

fn trim() {
    #[cfg(target_env = "gnu")]
    unsafe {
        glibc::malloc_trim(0);
    }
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
}
