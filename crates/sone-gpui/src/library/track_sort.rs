use serde_json::{json, Value};
use tidal_client::tidal_api::TidalTrack;

use crate::library::track_list::format_artist_names;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Artist,
    Album,
    Date,
    Length,
}

impl SortColumn {
    const ALL: [Self; 5] = [
        Self::Name,
        Self::Artist,
        Self::Album,
        Self::Date,
        Self::Length,
    ];

    fn as_str(self) -> &'static str {
        match self {
            Self::Name => "NAME",
            Self::Artist => "ARTIST",
            Self::Album => "ALBUM",
            Self::Date => "DATE",
            Self::Length => "LENGTH",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackSort {
    pub column: SortColumn,
    pub is_ascending: bool,
}

impl Default for TrackSort {
    fn default() -> Self {
        Self {
            column: SortColumn::Date,
            is_ascending: false,
        }
    }
}

impl TrackSort {
    pub fn toggle(self, column: SortColumn) -> Self {
        Self {
            column,
            is_ascending: self.column != column || !self.is_ascending,
        }
    }

    pub fn to_value(self) -> Value {
        json!({
            "order": self.column.as_str(),
            "direction": if self.is_ascending { "ASC" } else { "DESC" },
        })
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        let order = value.get("order")?.as_str()?;
        Some(Self {
            column: SortColumn::ALL
                .into_iter()
                .find(|column| column.as_str() == order)?,
            is_ascending: value.get("direction")?.as_str()? == "ASC",
        })
    }

    pub fn apply(self, tracks: &mut [TidalTrack]) {
        self.apply_by(tracks, |track| track);
    }

    pub fn apply_by<T>(self, items: &mut [T], track: impl Fn(&T) -> &TidalTrack) {
        match self.column {
            SortColumn::Name => items.sort_by_cached_key(|item| track(item).title.to_lowercase()),
            SortColumn::Artist => {
                items.sort_by_cached_key(|item| format_artist_names(track(item)).to_lowercase())
            }
            SortColumn::Album => items.sort_by_cached_key(|item| {
                let album = track(item).album.as_ref();
                album.map(|album| album.title.to_lowercase())
            }),
            SortColumn::Date => items.sort_by_cached_key(|item| track(item).date_added.clone()),
            SortColumn::Length => items.sort_by_key(|item| track(item).duration),
        }
        if !self.is_ascending {
            items.reverse();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SortColumn, TrackSort};
    use tidal_client::tidal_api::TidalTrack;

    fn make_tracks() -> Vec<TidalTrack> {
        [
            (1, "beta", "Zoe", "One", "2026-01-02", 30),
            (2, "Alpha", "adam", "two", "2026-01-03", 20),
            (3, "Вера", "Ян", "Три", "2026-01-01", 10),
        ]
        .into_iter()
        .map(|(id, title, artist, album, date, duration)| {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "title": title,
                "duration": duration,
                "dateAdded": date,
                "artist": { "id": 1, "name": artist },
                "album": { "id": 1, "title": album },
            }))
            .unwrap()
        })
        .collect()
    }

    fn sort_ids(column: SortColumn, is_ascending: bool) -> Vec<u64> {
        let mut tracks = make_tracks();
        TrackSort {
            column,
            is_ascending,
        }
        .apply(&mut tracks);
        tracks.iter().map(|track| track.id).collect()
    }

    #[test]
    fn every_column_sorts_in_both_directions() {
        assert_eq!(sort_ids(SortColumn::Name, true), [2, 1, 3]);
        assert_eq!(sort_ids(SortColumn::Artist, true), [2, 1, 3]);
        assert_eq!(sort_ids(SortColumn::Album, true), [1, 2, 3]);
        assert_eq!(sort_ids(SortColumn::Date, true), [3, 1, 2]);
        assert_eq!(sort_ids(SortColumn::Length, false), [1, 2, 3]);
        assert_eq!(sort_ids(SortColumn::Date, false), [2, 1, 3]);
    }

    #[test]
    fn a_column_starts_ascending_and_then_flips() {
        let sort = TrackSort::default().toggle(SortColumn::Name);
        assert!(sort.is_ascending);
        assert!(!sort.toggle(SortColumn::Name).is_ascending);
        assert!(TrackSort::default().toggle(SortColumn::Date).is_ascending);
        assert_eq!(TrackSort::from_value(&sort.to_value()), Some(sort));
    }
}
