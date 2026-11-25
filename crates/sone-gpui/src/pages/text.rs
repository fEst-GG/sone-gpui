const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub fn release_year(date: &str) -> Option<&str> {
    let year = date.get(..4)?;
    year.chars().all(|c| c.is_ascii_digit()).then_some(year)
}

pub fn format_long_release_date(date: &str) -> String {
    let parse = |range: std::ops::Range<usize>| date.get(range)?.parse::<usize>().ok();
    match (parse(0..4), parse(5..7), parse(8..10)) {
        (Some(year), Some(month @ 1..=12), Some(day)) => {
            format!("{} {day}, {year}", MONTHS[month - 1]).to_uppercase()
        }
        _ => date.to_uppercase(),
    }
}

pub fn format_track_count(count: usize) -> String {
    format!("{count} TRACK{}", if count == 1 { "" } else { "S" })
}

use crate::player_bar::quality_badge::QualityTier;

pub fn resolve_quality_tier(tags: &[&str], audio_quality: Option<&str>) -> Option<QualityTier> {
    if tags.contains(&"HIRES_LOSSLESS") {
        return Some(QualityTier::Max);
    }
    if tags.contains(&"LOSSLESS") {
        return Some(QualityTier::HiFi);
    }
    QualityTier::parse(audio_quality?)
}

#[cfg(test)]
mod tests {
    use super::{format_long_release_date, format_track_count, release_year, resolve_quality_tier};
    use crate::player_bar::quality_badge::QualityTier;

    #[test]
    fn dates_are_spelled_out_in_capitals() {
        assert_eq!(format_long_release_date("2024-05-01"), "MAY 1, 2024");
        assert_eq!(format_long_release_date("garbage"), "GARBAGE");
        assert_eq!(release_year("2024-05-01"), Some("2024"));
        assert_eq!(release_year("x"), None);
    }

    #[test]
    fn metadata_tags_outrank_the_audio_quality_field() {
        assert_eq!(
            resolve_quality_tier(&["HIRES_LOSSLESS"], Some("HIGH")).unwrap(),
            QualityTier::Max
        );
        assert_eq!(
            resolve_quality_tier(&[], Some("LOSSLESS")).unwrap().label(),
            "LOSSLESS"
        );
        assert_eq!(
            resolve_quality_tier(&[], Some("HIGH")).unwrap(),
            QualityTier::High
        );
        assert!(resolve_quality_tier(&[], None).is_none());
    }

    #[test]
    fn a_single_track_is_not_pluralized() {
        assert_eq!(format_track_count(1), "1 TRACK");
        assert_eq!(format_track_count(12), "12 TRACKS");
    }
}
