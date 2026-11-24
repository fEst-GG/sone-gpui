use std::cmp::Reverse;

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
        tracks.sort_by_cached_key(|track| (Reverse(track.date_added.clone()), track.id));
        match self.column {
            SortColumn::Name => self.sort_by_key(tracks, |track| track.title.to_lowercase()),
            SortColumn::Artist => {
                self.sort_by_key(tracks, |track| format_artist_names(track).to_lowercase())
            }
            SortColumn::Album => self.sort_by_key(tracks, |track| {
                let album = track.album.as_ref();
                album.map(|album| album.title.to_lowercase())
            }),
            SortColumn::Date => self.sort_by_key(tracks, |track| track.date_added.clone()),
            SortColumn::Length => self.sort_by_key(tracks, |track| track.duration),
        }
    }

    fn sort_by_key<K: Ord>(self, tracks: &mut [TidalTrack], key: impl Fn(&TidalTrack) -> K) {
        match self.is_ascending {
            true => tracks.sort_by_cached_key(key),
            false => tracks.sort_by_cached_key(|track| Reverse(key(track))),
        }
    }
}

pub fn is_match(track: &TidalTrack, query: &str) -> bool {
    let contains = |text: &str| text.to_lowercase().contains(query);
    contains(&track.title)
        || track.artist.as_ref().is_some_and(|a| contains(&a.name))
        || track
            .artists
            .iter()
            .flatten()
            .any(|artist| contains(&artist.name))
        || track.album.as_ref().is_some_and(|a| contains(&a.title))
}

#[cfg(test)]
mod tests {
    use super::{is_match, SortColumn, TrackSort};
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
    fn tracks_that_tie_are_ordered_the_same_whatever_the_sort_before() {
        let sort = |column, is_ascending| TrackSort {
            column,
            is_ascending,
        };
        for is_ascending in [true, false] {
            let mut tracks = make_tracks();
            for track in &mut tracks {
                track.duration = 10;
            }
            let mut other_tracks = tracks.clone();
            sort(SortColumn::Name, true).apply(&mut tracks);
            sort(SortColumn::Album, false).apply(&mut other_tracks);

            sort(SortColumn::Length, is_ascending).apply(&mut tracks);
            sort(SortColumn::Length, is_ascending).apply(&mut other_tracks);

            for tracks in [tracks, other_tracks] {
                let ids: Vec<u64> = tracks.iter().map(|track| track.id).collect();
                assert_eq!(ids, [2, 1, 3]);
            }
        }
    }

    #[test]
    fn a_column_starts_ascending_and_then_flips() {
        let sort = TrackSort::default().toggle(SortColumn::Name);
        assert!(sort.is_ascending);
        assert!(!sort.toggle(SortColumn::Name).is_ascending);
        assert!(TrackSort::default().toggle(SortColumn::Date).is_ascending);
        assert_eq!(TrackSort::from_value(&sort.to_value()), Some(sort));
    }

    #[test]
    fn the_filter_looks_at_title_artists_and_album() {
        let tracks = make_tracks();
        let matches = |query: &str| -> Vec<u64> {
            tracks
                .iter()
                .filter(|track| is_match(track, query))
                .map(|track| track.id)
                .collect()
        };
        assert_eq!(matches("вер"), [3]);
        assert_eq!(matches("adam"), [2]);
        assert_eq!(matches("one"), [1]);
    }
}
