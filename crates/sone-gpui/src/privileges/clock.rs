pub(crate) fn format_clock(at_ms: u64, utc_offset_secs: i64) -> String {
    let day_secs = ((at_ms / 1000) as i64 + utc_offset_secs).rem_euclid(86_400);
    format!("{:02}:{:02}", day_secs / 3600, day_secs % 3600 / 60)
}

pub(crate) fn local_utc_offset_secs(at_ms: u64) -> i64 {
    let time = (at_ms / 1000) as libc::time_t;
    let mut parts = std::mem::MaybeUninit::<libc::tm>::uninit();
    // SAFETY: both pointers are valid for the call and localtime_r fills `parts` when it succeeds.
    let result = unsafe { libc::localtime_r(&time, parts.as_mut_ptr()) };
    if result.is_null() {
        return 0;
    }
    // SAFETY: localtime_r returned non-null, so it initialized `parts`.
    unsafe { parts.assume_init() }.tm_gmtoff
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_shows_the_hour_and_minute_at_a_utc_offset() {
        let at_ms = 1_700_000_000_123;
        let cases = [
            (0, "22:13"),
            (3600, "23:13"),
            (-8 * 3600, "14:13"),
            (7200, "00:13"),
        ];
        for (offset, expected) in cases {
            assert_eq!(format_clock(at_ms, offset), expected, "offset {offset}");
        }
    }
}
