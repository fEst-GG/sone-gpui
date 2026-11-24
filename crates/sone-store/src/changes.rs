use std::collections::BTreeMap;

use rusqlite::Transaction;

use crate::StoreError;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemChanges {
    pub added_ids: Vec<String>,
    pub removed_ids: Vec<String>,
    pub updated_ids: Vec<String>,
}

impl ItemChanges {
    pub fn is_empty(&self) -> bool {
        self.added_ids.is_empty() && self.removed_ids.is_empty() && self.updated_ids.is_empty()
    }

    pub(crate) fn between(old_snapshot: &Snapshot, new_snapshot: &Snapshot) -> Self {
        let mut changes = Self::default();
        for (key, item) in new_snapshot {
            match old_snapshot.get(key) {
                None => changes.added_ids.push(key.1.clone()),
                Some(stored_item) if stored_item != item => changes.updated_ids.push(key.1.clone()),
                Some(_) => {}
            }
        }
        changes.removed_ids = old_snapshot
            .keys()
            .filter(|key| !new_snapshot.contains_key(*key))
            .map(|key| key.1.clone())
            .collect();
        changes
    }
}

pub(crate) type Snapshot = BTreeMap<(String, String), String>;

pub(crate) fn take_snapshot(transaction: &Transaction) -> Result<Snapshot, StoreError> {
    let mut statement = transaction.prepare_cached(
        "SELECT i.item_kind, i.item_id, json_array(i.folder_id, f.name, p.title,
                p.description, p.image, p.duration, p.number_of_tracks, p.number_of_videos,
                p.creator_id, p.creator_name, p.is_public, p.last_modified)
         FROM folder_items i
         LEFT JOIN folders f ON i.item_kind = 'folder' AND f.id = i.item_id
         LEFT JOIN playlists p ON i.item_kind = 'playlist' AND p.uuid = i.item_id",
    )?;
    let rows = statement.query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}
