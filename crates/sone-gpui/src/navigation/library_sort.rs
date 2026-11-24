use serde_json::{json, Value};
use sone_store::{Favorite, FolderEntry, FolderItem};

use super::LibraryFilter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibrarySort {
    pub order: &'static str,
    pub is_ascending: bool,
}

pub struct SortOption {
    pub order: &'static str,
    pub label: &'static str,
}

const fn sort_option(order: &'static str, label: &'static str) -> SortOption {
    SortOption { order, label }
}

const PLAYLIST_OPTIONS: [SortOption; 3] = [
    sort_option("DATE", "Date added"),
    sort_option("DATE_UPDATED", "Last updated"),
    sort_option("NAME", "Name"),
];
const ALBUM_OPTIONS: [SortOption; 4] = [
    sort_option("DATE", "Date added"),
    sort_option("NAME", "Name"),
    sort_option("ARTIST", "Artist"),
    sort_option("RELEASE_DATE", "Release date"),
];
const ARTIST_OPTIONS: [SortOption; 2] = [
    sort_option("DATE", "Date added"),
    sort_option("NAME", "Name"),
];
const MIX_OPTIONS: [SortOption; 3] = [
    sort_option("DATE", "Date added"),
    sort_option("NAME", "Name"),
    sort_option("MIX_TYPE", "Type"),
];

impl LibrarySort {
    pub fn default_for(filter: LibraryFilter) -> Self {
        let order = match filter {
            LibraryFilter::Playlists => "DATE_UPDATED",
            _ => "DATE",
        };
        Self {
            order,
            is_ascending: false,
        }
    }

    pub fn options(filter: LibraryFilter) -> &'static [SortOption] {
        match filter {
            LibraryFilter::Playlists => &PLAYLIST_OPTIONS,
            LibraryFilter::Albums => &ALBUM_OPTIONS,
            LibraryFilter::Artists => &ARTIST_OPTIONS,
            LibraryFilter::Mixes => &MIX_OPTIONS,
        }
    }

    pub fn label(&self, filter: LibraryFilter) -> &'static str {
        Self::options(filter)
            .iter()
            .find(|option| option.order == self.order)
            .map_or("Date added", |option| option.label)
    }

    pub fn direction(&self) -> &'static str {
        if self.is_ascending {
            "ASC"
        } else {
            "DESC"
        }
    }

    pub fn select(self, order: &'static str) -> Self {
        if self.order == order {
            return Self {
                order,
                is_ascending: !self.is_ascending,
            };
        }
        Self {
            order,
            is_ascending: order == "NAME",
        }
    }

    pub fn preference_key(filter: LibraryFilter) -> String {
        format!("library-sort-{}", filter.label().to_lowercase())
    }

    pub fn to_value(self) -> Value {
        json!({ "order": self.order, "direction": self.direction() })
    }

    pub fn from_value(filter: LibraryFilter, value: &Value) -> Option<Self> {
        let order = value.get("order")?.as_str()?;
        let option = Self::options(filter)
            .iter()
            .find(|option| option.order == order)?;
        Some(Self {
            order: option.order,
            is_ascending: value.get("direction")?.as_str()? == "ASC",
        })
    }

    fn apply<T>(self, items: &mut [T], key: impl Fn(&T) -> String) {
        items.sort_by_cached_key(|item| key(item));
        if !self.is_ascending {
            items.reverse();
        }
    }

    pub fn sort_entries(self, entries: &mut [FolderEntry]) {
        self.apply(entries, |entry| match (&entry.item, self.order) {
            (FolderItem::Folder(folder), "NAME") => folder.name.to_lowercase(),
            (FolderItem::Playlist(playlist), "NAME") => playlist.title.to_lowercase(),
            (FolderItem::Folder(folder), "DATE_UPDATED") => folder.last_modified.clone(),
            (FolderItem::Playlist(playlist), "DATE_UPDATED") => playlist.last_modified.clone(),
            _ => entry.added_at.clone(),
        });
    }

    pub fn sort_favorites(self, favorites: &mut [Favorite]) {
        let text = |favorite: &Favorite, path: &str| {
            favorite
                .item
                .pointer(path)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_lowercase()
        };
        self.apply(favorites, |favorite| match self.order {
            "NAME" => {
                let name = text(favorite, "/title");
                if name.is_empty() {
                    text(favorite, "/name")
                } else {
                    name
                }
            }
            "ARTIST" => text(favorite, "/artist/name"),
            "RELEASE_DATE" => text(favorite, "/releaseDate"),
            "MIX_TYPE" => text(favorite, "/mixType"),
            _ => favorite.added_at.clone(),
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sone_store::Favorite;

    use super::{LibraryFilter, LibrarySort};

    fn album(id: &str, title: &str, artist: &str, added_at: &str) -> Favorite {
        Favorite {
            id: id.into(),
            added_at: added_at.into(),
            item: json!({ "title": title, "artist": { "name": artist } }),
        }
    }

    fn ids(favorites: &[Favorite]) -> Vec<&str> {
        favorites
            .iter()
            .map(|favorite| favorite.id.as_str())
            .collect()
    }

    #[test]
    fn selecting_the_same_order_flips_the_direction_and_a_new_one_resets_it() {
        let sort = LibrarySort::default_for(LibraryFilter::Albums);
        assert!(!sort.is_ascending);
        assert!(sort.select("DATE").is_ascending);
        assert!(sort.select("NAME").is_ascending);
        assert!(!sort.select("ARTIST").is_ascending);
    }

    #[test]
    fn favorites_sort_by_the_chosen_order() {
        let mut favorites = vec![
            album("1", "beta", "Zoe", "2026-01-01"),
            album("2", "Alpha", "adam", "2026-01-03"),
            album("3", "gamma", "Mia", "2026-01-02"),
        ];
        let sort = |order, is_ascending| LibrarySort {
            order,
            is_ascending,
        };
        sort("NAME", true).sort_favorites(&mut favorites);
        assert_eq!(ids(&favorites), ["2", "1", "3"]);
        sort("ARTIST", false).sort_favorites(&mut favorites);
        assert_eq!(ids(&favorites), ["1", "3", "2"]);
        sort("DATE", false).sort_favorites(&mut favorites);
        assert_eq!(ids(&favorites), ["2", "3", "1"]);
    }

    #[test]
    fn a_stored_sort_survives_a_round_trip_and_ignores_unknown_orders() {
        let sort = LibrarySort {
            order: "RELEASE_DATE",
            is_ascending: true,
        };
        let value = sort.to_value();
        assert_eq!(
            LibrarySort::from_value(LibraryFilter::Albums, &value),
            Some(sort)
        );
        assert_eq!(
            LibrarySort::from_value(LibraryFilter::Playlists, &value),
            None
        );
    }
}
