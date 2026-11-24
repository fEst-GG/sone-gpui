use rusqlite::{params, OptionalExtension, Transaction};

use crate::changes::{take_snapshot, ItemChanges};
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderContents {
    pub folder_id: String,
    pub entries: Vec<FolderEntry>,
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

    fn change_items(
        &self,
        change: impl FnOnce(&Transaction) -> Result<(), StoreError>,
    ) -> Result<ItemChanges, StoreError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let old_snapshot = take_snapshot(&transaction)?;
        change(&transaction)?;
        remove_orphans(&transaction)?;
        let new_snapshot = take_snapshot(&transaction)?;
        transaction.commit()?;
        Ok(ItemChanges::between(&old_snapshot, &new_snapshot))
    }

    pub fn replace_folders(&self, contents: &[FolderContents]) -> Result<ItemChanges, StoreError> {
        self.change_items(|transaction| {
            contents.iter().try_for_each(|folder| {
                write_folder(transaction, &folder.folder_id, &folder.entries)
            })
        })
    }

    pub fn insert_folder_entry(
        &self,
        folder_id: &str,
        entry: &FolderEntry,
    ) -> Result<ItemChanges, StoreError> {
        let mut entries = self.folder_entries(folder_id)?;
        entries.retain(|other| other.item.key() != entry.item.key());
        let folder_count = entries
            .iter()
            .filter(|other| matches!(other.item, FolderItem::Folder(_)))
            .count();
        let position = match entry.item {
            FolderItem::Folder(_) => 0,
            FolderItem::Playlist(_) => folder_count,
        };
        entries.insert(position, entry.clone());
        self.change_items(|transaction| write_folder(transaction, folder_id, &entries))
    }

    pub fn remove_folder_entry(&self, item_id: &str) -> Result<ItemChanges, StoreError> {
        self.change_items(|transaction| {
            transaction.execute(
                "DELETE FROM folder_items WHERE item_id = ?1",
                params![item_id],
            )?;
            Ok(())
        })
    }

    pub fn move_playlist(&self, uuid: &str, folder_id: &str) -> Result<ItemChanges, StoreError> {
        self.change_items(|transaction| {
            transaction.execute(
                "UPDATE folder_items SET position = position + 1
                 WHERE folder_id = ?1 AND item_kind = 'playlist'",
                params![folder_id],
            )?;
            transaction.execute(
                "UPDATE folder_items SET folder_id = ?2,
                    position = (SELECT COUNT(*) FROM folder_items
                                WHERE folder_id = ?2 AND item_kind = 'folder')
                 WHERE item_kind = 'playlist' AND item_id = ?1",
                params![uuid, folder_id],
            )?;
            Ok(())
        })
    }

    pub fn rename_folder(&self, folder_id: &str, name: &str) -> Result<ItemChanges, StoreError> {
        self.change_items(|transaction| {
            transaction.execute(
                "UPDATE folders SET name = ?2 WHERE id = ?1",
                params![folder_id, name],
            )?;
            Ok(())
        })
    }

    pub fn save_playlist(&self, playlist: &Playlist) -> Result<ItemChanges, StoreError> {
        self.change_items(|transaction| upsert_playlist(transaction, playlist))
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
         DELETE FROM sync_state WHERE collection LIKE 'folder:%'
            AND collection != 'folder:root'
            AND substr(collection, 8) NOT IN
                (SELECT item_id FROM folder_items WHERE item_kind = 'folder');
         DELETE FROM folders WHERE id NOT IN
            (SELECT item_id FROM folder_items WHERE item_kind = 'folder');
         DELETE FROM playlists WHERE uuid NOT IN
            (SELECT item_id FROM folder_items WHERE item_kind = 'playlist');",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
