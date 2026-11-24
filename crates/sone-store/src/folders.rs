use std::collections::HashMap;

use rusqlite::{params, OptionalExtension, Transaction};

use crate::playlists::{read_playlist, upsert_playlist, PLAYLIST_COLUMNS};
use crate::{LibraryStore, Playlist, StoreError};

pub const ROOT_FOLDER_ID: &str = "root";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folder {
    pub id: String,
    pub name: String,
    pub last_modified: String,
    pub number_of_items: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderItem {
    Folder(Folder),
    Playlist(Playlist),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    pub item: FolderItem,
    pub added_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemChanges {
    pub added_ids: Vec<String>,
    pub removed_ids: Vec<String>,
    pub updated_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderContents {
    pub folder_id: String,
    pub entries: Vec<FolderEntry>,
}

impl ItemChanges {
    pub fn is_empty(&self) -> bool {
        self.added_ids.is_empty() && self.removed_ids.is_empty() && self.updated_ids.is_empty()
    }

    fn record(&mut self, stored_entries: &[FolderEntry], entries: &[FolderEntry]) {
        let mut stored_items: HashMap<_, _> = stored_entries
            .iter()
            .map(|entry| (entry.item.key(), &entry.item))
            .collect();
        for entry in entries {
            let id = entry.item.id().to_string();
            match stored_items.remove(&entry.item.key()) {
                None => self.added_ids.push(id),
                Some(item) if !item.is_same_revision(&entry.item) => self.updated_ids.push(id),
                Some(_) => {}
            }
        }
        self.removed_ids
            .extend(stored_items.keys().map(|(_, id)| id.to_string()));
    }

    fn merge_moves(&mut self) {
        let (moved_ids, removed_ids) = std::mem::take(&mut self.removed_ids)
            .into_iter()
            .partition::<Vec<_>, _>(|id| self.added_ids.contains(id));
        self.added_ids.retain(|id| !moved_ids.contains(id));
        self.updated_ids.extend(moved_ids);
        self.removed_ids = removed_ids;
        self.removed_ids.sort();
    }
}

impl FolderItem {
    pub fn id(&self) -> &str {
        match self {
            Self::Folder(folder) => &folder.id,
            Self::Playlist(playlist) => &playlist.uuid,
        }
    }

    fn key(&self) -> (&'static str, &str) {
        (self.kind(), self.id())
    }

    fn is_same_revision(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Folder(folder), Self::Folder(other)) => folder.name == other.name,
            (Self::Playlist(playlist), Self::Playlist(other)) => playlist == other,
            _ => false,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Folder(_) => "folder",
            Self::Playlist(_) => "playlist",
        }
    }
}

impl LibraryStore {
    pub fn folder_entries(&self, folder_id: &str) -> Result<Vec<FolderEntry>, StoreError> {
        let connection = self.lock();
        let sql = format!(
            "SELECT i.item_kind, i.added_at, f.id, f.name, f.last_modified,
                    (SELECT COUNT(*) FROM folder_items c WHERE c.folder_id = f.id),
                    {PLAYLIST_COLUMNS}
             FROM folder_items i
             LEFT JOIN folders f ON i.item_kind = 'folder' AND f.id = i.item_id
             LEFT JOIN playlists p ON i.item_kind = 'playlist' AND p.uuid = i.item_id
             WHERE i.folder_id = ?1 AND (f.id IS NOT NULL OR p.uuid IS NOT NULL)
             ORDER BY i.position"
        );
        let mut statement = connection.prepare_cached(&sql)?;
        let rows = statement.query_map(params![folder_id], |row| {
            let item = match row.get::<_, String>(0)?.as_str() {
                "folder" => FolderItem::Folder(Folder {
                    id: row.get(2)?,
                    name: row.get(3)?,
                    last_modified: row.get(4)?,
                    number_of_items: row.get(5)?,
                }),
                _ => FolderItem::Playlist(read_playlist(row, 6)?),
            };
            Ok(FolderEntry {
                item,
                added_at: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn folder_of_playlist(&self, uuid: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .lock()
            .query_row(
                "SELECT folder_id FROM folder_items
                 WHERE item_kind = 'playlist' AND item_id = ?1",
                params![uuid],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn replace_folders(&self, contents: &[FolderContents]) -> Result<ItemChanges, StoreError> {
        let mut changes = ItemChanges::default();
        for folder in contents {
            let stored_entries = self.folder_entries(&folder.folder_id)?;
            changes.record(&stored_entries, &folder.entries);
        }
        changes.merge_moves();

        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        for folder in contents {
            write_folder(&transaction, &folder.folder_id, &folder.entries)?;
        }
        remove_orphans(&transaction)?;
        transaction.commit()?;
        Ok(changes)
    }

    pub fn insert_folder_entry(
        &self,
        folder_id: &str,
        entry: &FolderEntry,
    ) -> Result<(), StoreError> {
        let mut entries = self.folder_entries(folder_id)?;
        entries.retain(|other| other.item.key() != entry.item.key());
        let folder_count = entries
            .iter()
            .filter(|other| matches!(other.item, FolderItem::Folder(_)))
            .count();
        entries.insert(folder_count, entry.clone());
        self.replace_folders(&[FolderContents {
            folder_id: folder_id.to_string(),
            entries,
        }])
        .map(|_| ())
    }

    pub fn remove_folder_entry(&self, item_id: &str) -> Result<(), StoreError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        transaction.execute(
            "DELETE FROM folder_items WHERE item_id = ?1",
            params![item_id],
        )?;
        remove_orphans(&transaction)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn move_playlist(&self, uuid: &str, folder_id: &str) -> Result<(), StoreError> {
        self.lock().execute(
            "UPDATE folder_items SET folder_id = ?2,
                position = (SELECT COALESCE(MIN(position), 0) - 1 FROM folder_items
                            WHERE folder_id = ?2 AND item_kind = 'playlist')
             WHERE item_kind = 'playlist' AND item_id = ?1",
            params![uuid, folder_id],
        )?;
        Ok(())
    }

    pub fn rename_folder(&self, folder_id: &str, name: &str) -> Result<(), StoreError> {
        self.lock().execute(
            "UPDATE folders SET name = ?2 WHERE id = ?1",
            params![folder_id, name],
        )?;
        Ok(())
    }

    pub fn folder(&self, folder_id: &str) -> Result<Option<Folder>, StoreError> {
        Ok(self
            .lock()
            .query_row(
                "SELECT id, name, last_modified,
                    (SELECT COUNT(*) FROM folder_items WHERE folder_id = ?1)
                 FROM folders WHERE id = ?1",
                params![folder_id],
                |row| {
                    Ok(Folder {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        last_modified: row.get(2)?,
                        number_of_items: row.get(3)?,
                    })
                },
            )
            .optional()?)
    }
}

fn write_folder(
    transaction: &Transaction,
    folder_id: &str,
    entries: &[FolderEntry],
) -> Result<(), StoreError> {
    transaction.execute(
        "DELETE FROM folder_items WHERE folder_id = ?1",
        params![folder_id],
    )?;
    for (position, entry) in entries.iter().enumerate() {
        match &entry.item {
            FolderItem::Folder(folder) => upsert_folder(transaction, folder)?,
            FolderItem::Playlist(playlist) => upsert_playlist(transaction, playlist)?,
        }
        insert_folder_item(transaction, folder_id, position as i64, entry)?;
    }
    Ok(())
}

fn upsert_folder(transaction: &Transaction, folder: &Folder) -> Result<(), StoreError> {
    transaction
        .prepare_cached(
            "INSERT OR REPLACE INTO folders (id, name, last_modified) VALUES (?1, ?2, ?3)",
        )?
        .execute(params![folder.id, folder.name, folder.last_modified])?;
    Ok(())
}

fn insert_folder_item(
    transaction: &Transaction,
    folder_id: &str,
    position: i64,
    entry: &FolderEntry,
) -> Result<(), StoreError> {
    transaction
        .prepare_cached(
            "INSERT OR REPLACE INTO folder_items
             (folder_id, item_kind, item_id, position, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?
        .execute(params![
            folder_id,
            entry.item.kind(),
            entry.item.id(),
            position,
            entry.added_at
        ])?;
    Ok(())
}

fn remove_orphans(transaction: &Transaction) -> Result<(), StoreError> {
    transaction.execute_batch(
        "WITH RECURSIVE reachable (id) AS (
            SELECT 'root'
            UNION
            SELECT i.item_id FROM folder_items i JOIN reachable r ON i.folder_id = r.id
            WHERE i.item_kind = 'folder'
         )
         DELETE FROM folder_items WHERE folder_id NOT IN (SELECT id FROM reachable);
         DELETE FROM folders WHERE id NOT IN
            (SELECT item_id FROM folder_items WHERE item_kind = 'folder');
         DELETE FROM playlists WHERE uuid NOT IN
            (SELECT item_id FROM folder_items WHERE item_kind = 'playlist');",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
