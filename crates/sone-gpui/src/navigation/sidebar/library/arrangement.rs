use std::cmp::Reverse;

use serde_json::{json, Value};

use super::entry::{EntryTarget, LibraryEntry};
use crate::collection::{Library, RecentKind};

pub(super) const SORT_PREFERENCE: &str = "sidebar-sort";
pub(super) const VIEW_PREFERENCE: &str = "sidebar-view";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ListOrder {
    Recents,
    RecentlyAdded,
    Alphabetical,
    Creator,
}

impl ListOrder {
    pub const ALL: [ListOrder; 4] = [
        ListOrder::Recents,
        ListOrder::RecentlyAdded,
        ListOrder::Alphabetical,
        ListOrder::Creator,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ListOrder::Recents => "Recents",
            ListOrder::RecentlyAdded => "Recently added",
            ListOrder::Alphabetical => "Alphabetical",
            ListOrder::Creator => "Creator",
        }
    }

    fn key(self) -> &'static str {
        match self {
            ListOrder::Recents => "RECENTS",
            ListOrder::RecentlyAdded => "RECENTLY_ADDED",
            ListOrder::Alphabetical => "ALPHABETICAL",
            ListOrder::Creator => "CREATOR",
        }
    }

    fn is_ascending_by_default(self) -> bool {
        matches!(self, ListOrder::Alphabetical | ListOrder::Creator)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ListSort {
    pub order: ListOrder,
    pub is_ascending: bool,
}

impl Default for ListSort {
    fn default() -> Self {
        Self::new(ListOrder::Recents)
    }
}

impl ListSort {
    fn new(order: ListOrder) -> Self {
        Self {
            order,
            is_ascending: order.is_ascending_by_default(),
        }
    }

    pub fn select(self, order: ListOrder) -> Self {
        match self.order == order {
            true => Self {
                is_ascending: !self.is_ascending,
                ..self
            },
            false => Self::new(order),
        }
    }

    pub fn to_value(self) -> Value {
        let direction = if self.is_ascending { "ASC" } else { "DESC" };
        json!({ "order": self.order.key(), "direction": direction })
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        let key = value.get("order")?.as_str()?;
        let order = ListOrder::ALL
            .into_iter()
            .find(|order| order.key() == key)?;
        Some(Self {
            order,
            is_ascending: value.get("direction")?.as_str()? == "ASC",
        })
    }

    pub fn sort(self, entries: &mut [LibraryEntry], library: &Library, use_pins: bool) {
        let rank = |entry: &LibraryEntry| {
            let (kind, id) = match &entry.target {
                EntryTarget::Playlist(playlist) => (RecentKind::Playlists, playlist.uuid.as_str()),
                EntryTarget::Folder(folder) => (RecentKind::Folders, folder.id.as_str()),
                _ => return usize::MAX,
            };
            let recents = library.recent_ids(kind);
            recents
                .iter()
                .position(|recent| recent == id)
                .unwrap_or(usize::MAX)
        };
        entries.sort_by_cached_key(|entry| match self.order {
            ListOrder::Recents => (rank(entry), String::new(), Reverse(entry.added_at.clone())),
            ListOrder::RecentlyAdded => (0, String::new(), Reverse(entry.added_at.clone())),
            ListOrder::Alphabetical => (0, entry.title.to_lowercase(), Reverse(String::new())),
            ListOrder::Creator => (
                0,
                format!(
                    "{}\0{}",
                    entry.creator.to_lowercase(),
                    entry.title.to_lowercase()
                ),
                Reverse(String::new()),
            ),
        });
        if self.is_ascending != self.order.is_ascending_by_default() {
            entries.reverse();
        }
        let pins = match use_pins {
            true => library.pinned_keys(),
            false => &[],
        };
        for entry in entries.iter_mut() {
            entry.is_pinned = pins.contains(&entry.key);
        }
        entries.sort_by_key(|entry| match &entry.target {
            EntryTarget::Loved => 0,
            _ => {
                1 + pins
                    .iter()
                    .position(|key| *key == entry.key)
                    .unwrap_or(pins.len())
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{ListOrder, ListSort};

    #[test]
    fn selecting_the_same_order_flips_it_and_a_new_one_starts_at_its_default() {
        let sort = ListSort::default();
        assert_eq!(sort.order, ListOrder::Recents);
        assert!(!sort.is_ascending);
        assert!(sort.select(ListOrder::Recents).is_ascending);
        assert!(sort.select(ListOrder::Alphabetical).is_ascending);
        assert!(
            !sort
                .select(ListOrder::Alphabetical)
                .select(ListOrder::RecentlyAdded)
                .is_ascending
        );
    }

    #[test]
    fn a_stored_sort_survives_a_round_trip_and_unknown_values_are_ignored() {
        let sort = ListSort::default()
            .select(ListOrder::Creator)
            .select(ListOrder::Creator);
        assert_eq!(ListSort::from_value(&sort.to_value()), Some(sort));
        assert_eq!(
            ListSort::from_value(&json!({ "order": "NAME", "direction": "ASC" })),
            None
        );
        assert_eq!(ListSort::from_value(&json!("RECENTS")), None);
    }
}
