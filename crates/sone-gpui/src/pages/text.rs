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

pub fn release_date_long(date: &str) -> String {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityTier {
    Max,
    HiFi,
    High,
}

pub fn quality_badge(
    tags: &[&str],
    audio_quality: Option<&str>,
) -> Option<(&'static str, QualityTier)> {
    if tags.contains(&"HIRES_LOSSLESS") {
        return Some(("HI-RES LOSSLESS", QualityTier::Max));
    }
    if tags.contains(&"LOSSLESS") {
        return Some(("LOSSLESS", QualityTier::HiFi));
    }
    match audio_quality? {
        "HI_RES_LOSSLESS" | "HI_RES" => Some(("HI-RES LOSSLESS", QualityTier::Max)),
        "LOSSLESS" => Some(("LOSSLESS", QualityTier::HiFi)),
        "HIGH" => Some(("HIGH", QualityTier::High)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{format_track_count, quality_badge, release_date_long, release_year, QualityTier};

    #[test]
    fn dates_are_spelled_out_in_capitals() {
        assert_eq!(release_date_long("2024-05-01"), "MAY 1, 2024");
        assert_eq!(release_date_long("garbage"), "GARBAGE");
        assert_eq!(release_year("2024-05-01"), Some("2024"));
        assert_eq!(release_year("x"), None);
    }

    #[test]
    fn metadata_tags_outrank_the_audio_quality_field() {
        assert_eq!(
            quality_badge(&["HIRES_LOSSLESS"], Some("HIGH")).unwrap().1,
            QualityTier::Max
        );
        assert_eq!(quality_badge(&[], Some("LOSSLESS")).unwrap().0, "LOSSLESS");
        assert_eq!(
            quality_badge(&[], Some("HIGH")).unwrap().1,
            QualityTier::High
        );
        assert!(quality_badge(&[], None).is_none());
    }

    #[test]
    fn a_single_track_is_not_pluralized() {
        assert_eq!(format_track_count(1), "1 TRACK");
        assert_eq!(format_track_count(12), "12 TRACKS");
    }
}
