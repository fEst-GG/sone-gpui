use std::path::{Path, PathBuf};

const MAX_HISTORY: usize = 10;
const FILE_NAME: &str = "search-history.json";

pub fn resolve_history_path(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name(FILE_NAME)
}

pub fn load(path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(entries) = serde_json::from_str::<Vec<serde_json::Value>>(&text) else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter_map(|entry| entry.as_str().map(str::to_string))
        .take(MAX_HISTORY)
        .collect()
}

pub fn save(path: &Path, history: &[String]) {
    let recent_history = &history[..history.len().min(MAX_HISTORY)];
    let Ok(text) = serde_json::to_string(recent_history) else {
        return;
    };
    if let Err(e) = std::fs::write(path, text) {
        log::warn!("[search] history was not saved: {e}");
    }
}

pub fn with_query(history: &[String], query: &str) -> Vec<String> {
    let trimmed_query = query.trim();
    if trimmed_query.is_empty() {
        return history.to_vec();
    }
    std::iter::once(trimmed_query.to_string())
        .chain(
            history
                .iter()
                .filter(|entry| !entry.eq_ignore_ascii_case(trimmed_query))
                .cloned(),
        )
        .take(MAX_HISTORY)
        .collect()
}

pub fn filter_out_query(history: &[String], query: &str) -> Vec<String> {
    history
        .iter()
        .filter(|entry| entry.as_str() != query)
        .cloned()
        .collect()
}

pub fn filter_matching(history: &[String], query: &str) -> Vec<String> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return history.to_vec();
    }
    history
        .iter()
        .filter(|entry| {
            let lowercase_entry = entry.to_lowercase();
            lowercase_entry.contains(&needle) && lowercase_entry != needle
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_repeated_query_moves_to_the_front_without_duplicates() {
        let history = entries(&["alpha", "Beta", "gamma"]);
        assert_eq!(
            with_query(&history, " beta "),
            entries(&["beta", "alpha", "gamma"])
        );
        assert_eq!(with_query(&history, "  "), history);
    }

    #[test]
    fn the_history_keeps_the_ten_latest_queries() {
        let mut history = Vec::new();
        for index in 0..12 {
            history = with_query(&history, &format!("query {index}"));
        }
        assert_eq!(history.len(), 10);
        assert_eq!(history[0], "query 11");
    }

    #[test]
    fn typing_filters_history_to_entries_that_extend_the_query() {
        let history = entries(&["daft punk", "punk", "radiohead"]);
        assert_eq!(filter_matching(&history, "punk"), entries(&["daft punk"]));
        assert_eq!(filter_matching(&history, ""), history);
    }

    #[test]
    fn history_survives_a_round_trip_through_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = resolve_history_path(&dir.path().join("settings.json"));
        assert!(load(&path).is_empty());
        save(&path, &entries(&["a", "b"]));
        assert_eq!(load(&path), entries(&["a", "b"]));
        assert_eq!(filter_out_query(&load(&path), "a"), entries(&["b"]));
    }
}
