use std::time::{SystemTime, UNIX_EPOCH};

const SECONDS_PER_DAY: i64 = 86_400;
const MONTH_NAMES: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn format_time(seconds: f32) -> String {
    let total = seconds.max(0.) as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

pub fn format_duration(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub fn format_total_duration(seconds: u32) -> String {
    let (hours, minutes, secs) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

pub fn format_date_added(date: &str) -> String {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0);
    format_date_added_at(date, now_secs)
}

fn format_date_added_at(date: &str, now_secs: i64) -> String {
    let Some((year, month, day, secs_of_day)) = parse_iso_date(date) else {
        return String::new();
    };
    let added_secs = to_epoch_days(year, month, day) * SECONDS_PER_DAY + secs_of_day;
    let diff_days = ((now_secs - added_secs).abs() + SECONDS_PER_DAY - 1) / SECONDS_PER_DAY;
    match diff_days {
        ..=7 => "This week".to_string(),
        8..=14 => "Last week".to_string(),
        15..=30 => "Last month".to_string(),
        _ => format!("{} {day}, {year}", MONTH_NAMES[month as usize - 1]),
    }
}

fn parse_iso_date(date: &str) -> Option<(i64, u32, u32, i64)> {
    let parse_field = |range: std::ops::Range<usize>| date.get(range)?.parse::<i64>().ok();
    let year = parse_field(0..4)?;
    let month = u32::try_from(parse_field(5..7)?)
        .ok()
        .filter(|m| (1..=12).contains(m))?;
    let day = u32::try_from(parse_field(8..10)?)
        .ok()
        .filter(|d| (1..=31).contains(d))?;
    let secs_of_day = match (
        parse_field(11..13),
        parse_field(14..16),
        parse_field(17..19),
    ) {
        (Some(hours), Some(minutes), Some(seconds)) => hours * 3600 + minutes * 60 + seconds,
        _ => 0,
    };
    Some((year, month, day, secs_of_day))
}

fn to_epoch_days(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted_month = (i64::from(month) + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::{
        format_date_added_at, format_duration, format_time, format_total_duration, to_epoch_days,
    };

    const NOV_24_2026: i64 = 1_795_478_400;

    #[test]
    fn times_and_durations_are_minutes_and_padded_seconds() {
        assert_eq!(format_time(0.), "0:00");
        assert_eq!(format_time(65.9), "1:05");
        assert_eq!(format_time(-3.), "0:00");
        assert_eq!(format_duration(245), "4:05");
        assert_eq!(format_duration(3600), "60:00");
        assert_eq!(format_total_duration(18_757), "5:12:37");
        assert_eq!(format_total_duration(245), "4:05");
    }

    #[test]
    fn civil_days_count_from_the_unix_epoch() {
        assert_eq!(to_epoch_days(1970, 1, 1), 0);
        assert_eq!(to_epoch_days(2000, 3, 1), 11_017);
        assert_eq!(to_epoch_days(2026, 11, 24) * 86_400, NOV_24_2026);
    }

    #[test]
    fn recent_dates_are_relative_and_older_ones_are_spelled_out() {
        assert_eq!(
            format_date_added_at("2026-11-20T10:00:00.000+0000", NOV_24_2026),
            "This week"
        );
        assert_eq!(format_date_added_at("2026-11-12", NOV_24_2026), "Last week");
        assert_eq!(
            format_date_added_at("2026-11-01", NOV_24_2026),
            "Last month"
        );
        assert_eq!(
            format_date_added_at("2024-05-01", NOV_24_2026),
            "May 1, 2024"
        );
        assert_eq!(format_date_added_at("not a date", NOV_24_2026), "");
    }
}
