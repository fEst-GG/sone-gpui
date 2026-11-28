use super::TrackQuery;

pub const DURATION_TOLERANCE_SECS: u32 = 3;

const LEADING_WORDS: [&str; 4] = ["feat", "ft", "featuring", "with"];
const VERSION_WORDS: [&str; 6] = ["mono", "stereo", "deluxe", "version", "edit", "explicit"];

fn is_suffix(text: &str) -> bool {
    let lowered = text.to_lowercase();
    let mut words = lowered
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let is_leading = words
        .clone()
        .next()
        .is_some_and(|word| LEADING_WORDS.contains(&word));
    is_leading || words.any(|word| word.starts_with("remaster") || VERSION_WORDS.contains(&word))
}

fn strip_groups(title: &str) -> String {
    let mut cleaned = String::new();
    let mut rest = title;
    while let Some(start) = rest.find(['(', '[']) {
        let close = if rest[start..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(length) = rest[start..].find(close) else {
            break;
        };
        let group = &rest[start + 1..start + length];
        cleaned.push_str(&rest[..start]);
        if !is_suffix(group) {
            cleaned.push_str(&rest[start..=start + length]);
        }
        rest = &rest[start + length + 1..];
    }
    cleaned.push_str(rest);
    cleaned
}

fn strip_tail(title: &str) -> &str {
    if let Some(index) = title.find(" - ") {
        if is_suffix(&title[index + 3..]) {
            return &title[..index];
        }
    }
    let lowered = title.to_ascii_lowercase();
    for word in [" feat.", " feat ", " ft.", " featuring "] {
        if let Some(index) = lowered.find(word) {
            return &title[..index];
        }
    }
    title
}

pub fn clean_title(title: &str) -> String {
    let without_groups = strip_groups(title);
    let tail = strip_tail(&without_groups)
        .split_whitespace()
        .collect::<Vec<_>>();
    match tail.is_empty() {
        true => title.trim().to_string(),
        false => tail.join(" "),
    }
}

pub fn normalize_text(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn is_same_title(wanted: &str, found: &str) -> bool {
    let (wanted, found) = (
        normalize_text(&clean_title(wanted)),
        normalize_text(&clean_title(found)),
    );
    !wanted.is_empty() && wanted == found
}

pub fn is_same_artist(wanted: &str, found: &str) -> bool {
    let (wanted, found) = (normalize_text(wanted), normalize_text(found));
    !wanted.is_empty() && (found.contains(&wanted) || wanted.contains(&found)) && !found.is_empty()
}

pub fn is_duration_close(wanted_secs: u32, found_secs: f64) -> bool {
    wanted_secs == 0
        || (found_secs - f64::from(wanted_secs)).abs() <= f64::from(DURATION_TOLERANCE_SECS)
}

pub struct Candidate<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub duration_secs: f64,
    pub is_synced: bool,
}

pub fn pick_best(query: &TrackQuery, candidates: &[Candidate<'_>]) -> Option<usize> {
    candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| {
            is_same_title(&query.title, candidate.title)
                && is_same_artist(&query.artist, candidate.artist)
                && is_duration_close(query.duration_secs, candidate.duration_secs)
        })
        .min_by(|(_, first), (_, second)| {
            let distance = |candidate: &Candidate<'_>| {
                (candidate.duration_secs - f64::from(query.duration_secs)).abs()
            };
            second
                .is_synced
                .cmp(&first.is_synced)
                .then(distance(first).total_cmp(&distance(second)))
        })
        .map(|(index, _)| index)
}
