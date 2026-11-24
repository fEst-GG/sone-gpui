use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::pages::item;
use crate::pages::json::JsonExt;

#[derive(Debug, Clone, PartialEq)]
pub struct FeedEntry {
    pub kind: String,
    pub occurred_at: String,
    pub item: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FeedGroup {
    pub label: &'static str,
    pub entries: Vec<FeedEntry>,
}

fn parse_month_index(date: &str) -> Option<i32> {
    let year = date.get(0..4)?.parse::<i32>().ok()?;
    let month = date.get(5..7)?.parse::<i32>().ok()?;
    (1..=12).contains(&month).then_some(year * 12 + month - 1)
}

pub fn current_month_index() -> i32 {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| (elapsed.as_secs() / 86_400) as i64)
        .unwrap_or(0);
    let shifted_days = days + 719_468;
    let era = shifted_days.div_euclid(146_097);
    let day_of_era = shifted_days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_shifted = (5 * day_of_year + 2) / 153;
    let month = if month_shifted < 10 {
        month_shifted + 3
    } else {
        month_shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year * 12) as i32 + month as i32 - 1
}

pub fn group_by_period(entries: Vec<FeedEntry>, now_month: i32) -> Vec<FeedGroup> {
    let mut buckets: [Vec<FeedEntry>; 3] = Default::default();
    for entry in entries {
        let Some(month) = parse_month_index(&entry.occurred_at) else {
            buckets[2].push(entry);
            continue;
        };
        let delta = now_month - month;
        let bucket = if delta <= 0 {
            0
        } else if delta == 1 {
            1
        } else {
            2
        };
        buckets[bucket].push(entry);
    }
    ["This month", "Last month", "Older"]
        .into_iter()
        .zip(buckets)
        .filter(|(_, entries)| !entries.is_empty())
        .map(|(label, entries)| FeedGroup { label, entries })
        .collect()
}

pub fn parse_feed(feed: &Value) -> Vec<FeedEntry> {
    feed.list("items")
        .iter()
        .map(|entry| FeedEntry {
            kind: entry.text("kind").unwrap_or("unknown").to_string(),
            occurred_at: entry.text("occurredAt").unwrap_or_default().to_string(),
            item: entry.get("item").cloned().unwrap_or(Value::Null),
        })
        .collect()
}

pub fn feed_subtitle(entry: &FeedEntry) -> String {
    if entry.kind == "album" {
        let artists = entry
            .item
            .list("artists")
            .iter()
            .filter_map(|artist| artist.text("name").filter(|name| !name.is_empty()))
            .collect::<Vec<_>>()
            .join(", ");
        let raw_type = entry.item.text("type").unwrap_or_default();
        let label = if raw_type == "EP" {
            "EP".to_string()
        } else {
            let mut chars = raw_type.chars();
            chars
                .next()
                .map(|first| first.to_string() + &chars.as_str().to_lowercase())
                .unwrap_or_default()
        };
        if !label.is_empty() && !artists.is_empty() {
            return format!("{label} by {artists}");
        }
        if !artists.is_empty() {
            return artists;
        }
    }
    item::subtitle(&entry.item, None)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{current_month_index, feed_subtitle, group_by_period, FeedEntry};
    use serde_json::Value;

    fn entry(kind: &str, occurred_at: &str, item: Value) -> FeedEntry {
        FeedEntry {
            kind: kind.into(),
            occurred_at: occurred_at.into(),
            item,
        }
    }

    #[test]
    fn entries_are_grouped_by_calendar_month_not_by_day_count() {
        let now = 2026 * 12;
        let groups = group_by_period(
            vec![
                entry("mix", "2026-01-01T00:00:00Z", json!({})),
                entry("album", "2025-12-31T00:00:00Z", json!({})),
                entry("album", "2025-06-10T00:00:00Z", json!({})),
                entry("album", "not a date", json!({})),
            ],
            now,
        );
        let labels: Vec<&str> = groups.iter().map(|group| group.label).collect();
        assert_eq!(labels, vec!["This month", "Last month", "Older"]);
        assert_eq!(
            groups[2].entries.len(),
            2,
            "unparseable dates land in Older"
        );
    }

    #[test]
    fn album_rows_read_as_release_type_by_artists() {
        let album = entry(
            "album",
            "2026-01-01",
            json!({ "type": "SINGLE", "artists": [{ "name": "A" }, { "name": "B" }] }),
        );
        assert_eq!(feed_subtitle(&album), "Single by A, B");
        let ep = entry(
            "album",
            "2026-01-01",
            json!({ "type": "EP", "artists": [{ "name": "A" }] }),
        );
        assert_eq!(feed_subtitle(&ep), "EP by A");
        let mix = entry("mix", "2026-01-01", json!({ "subTitle": "Daily" }));
        assert_eq!(feed_subtitle(&mix), "Daily");
    }

    #[test]
    fn the_current_month_is_a_plausible_month_index() {
        assert!(current_month_index() > 2026 * 12);
    }
}
