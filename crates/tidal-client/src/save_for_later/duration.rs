pub(super) fn iso_duration_seconds(iso: &str) -> u64 {
    parse_iso_duration(iso).unwrap_or(0)
}

fn parse_iso_duration(iso: &str) -> Option<u64> {
    let mut rest = iso.strip_prefix('P')?;
    let mut seconds = 0.;
    let mut is_time = false;
    let mut last_rank = None;
    while !rest.is_empty() {
        if let Some(after_marker) = rest.strip_prefix('T').filter(|_| !is_time) {
            is_time = true;
            rest = after_marker;
            continue;
        }
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
        let (number, tail) = rest.split_at(end);
        let unit = tail.chars().next()?;
        let value: f64 = number.parse().ok()?;
        let is_whole = !number.contains('.');
        let (rank, factor) = match (is_time, unit) {
            (false, 'D') if is_whole => (0, 86400.),
            (true, 'H') if is_whole => (1, 3600.),
            (true, 'M') if is_whole => (2, 60.),
            (true, 'S') => (3, 1.),
            _ => return None,
        };
        if last_rank.is_some_and(|last| last >= rank) {
            return None;
        }
        last_rank = Some(rank);
        seconds += value * factor;
        rest = &tail[1..];
    }
    Some(seconds.round() as u64)
}
