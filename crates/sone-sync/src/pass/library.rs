use sone_core::now_secs;
use sone_store::{FolderContents, FolderEntry, FolderItem, SyncState, ROOT_FOLDER_ID};
use tidal_client::tidal_api::Conditional;

use super::SyncMode;
use crate::collection::folder_collection;
use crate::event::CollectionKind;
use crate::payload::parse_folder_page;
use crate::{Collection, CollectionError};

struct FolderRead {
    folder_id: String,
    entries: Vec<FolderEntry>,
    state: SyncState,
}

impl Collection {
    pub(super) async fn sync_library(
        &self,
        user_id: u64,
        mode: SyncMode,
    ) -> Result<(), CollectionError> {
        let marker = self.pending_edits.marker();
        let mut reads = Vec::new();
        let mut folder_ids = vec![ROOT_FOLDER_ID.to_string()];
        while let Some(folder_id) = folder_ids.pop() {
            let entries = match self.read_folder(&folder_id, mode).await? {
                Some(folder_read) => {
                    let entries = folder_read.entries.clone();
                    reads.push(folder_read);
                    entries
                }
                None => self.store.folder_entries(&folder_id)?,
            };
            folder_ids.extend(entries.into_iter().filter_map(|entry| match entry.item {
                FolderItem::Folder(folder) => Some(folder.id),
                FolderItem::Playlist(_) => None,
            }));
        }
        self.check_account(user_id)?;
        if reads.is_empty() || self.pending_edits.is_library_edited(marker) {
            return Ok(());
        }
        let contents: Vec<FolderContents> = reads
            .iter()
            .map(|read| FolderContents {
                folder_id: read.folder_id.clone(),
                entries: read.entries.clone(),
            })
            .collect();
        let changes = self.store.replace_folders(&contents)?;
        for read in &reads {
            self.store
                .set_sync_state(&folder_collection(&read.folder_id), &read.state)?;
        }
        self.emit_changes(CollectionKind::Library, changes);
        Ok(())
    }

    async fn read_folder(
        &self,
        folder_id: &str,
        mode: SyncMode,
    ) -> Result<Option<FolderRead>, CollectionError> {
        let stored_state = self.store.sync_state(&folder_collection(folder_id))?;
        let stored_etag = stored_state
            .etag
            .as_deref()
            .filter(|_| mode == SyncMode::Delta);
        let Conditional::Modified { value, etag } = self
            .client
            .get_playlist_folder_page(folder_id, 0, None, stored_etag)
            .await?
        else {
            return Ok(None);
        };
        let mut page = parse_folder_page(&value);
        let state = SyncState {
            etag,
            cursor: None,
            last_modified: page.last_modified.take(),
            synced_at_secs: now_secs(),
        };
        let mut entries = page.entries;
        let mut offset = page.item_count;
        let mut cursor = page.cursor;
        while let Some(next_cursor) = cursor {
            let Conditional::Modified { value, .. } = self
                .client
                .get_playlist_folder_page(folder_id, offset, Some(&next_cursor), None)
                .await?
            else {
                break;
            };
            let page = parse_folder_page(&value);
            if page.item_count == 0 {
                break;
            }
            entries.extend(page.entries);
            offset += page.item_count;
            cursor = page.cursor.filter(|cursor| *cursor != next_cursor);
        }
        Ok(Some(FolderRead {
            folder_id: folder_id.to_string(),
            entries,
            state,
        }))
    }
}

#[cfg(test)]
mod tests;
