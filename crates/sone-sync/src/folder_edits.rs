use serde_json::Value;
use sone_store::{Folder, FolderEntry, FolderItem, ItemChanges, ROOT_FOLDER_ID};

use crate::{Collection, CollectionError};

fn format_playlist_trn(uuid: &str) -> String {
    format!("trn:playlist:{uuid}")
}

fn format_folder_trn(folder_id: &str) -> String {
    format!("trn:folder:{folder_id}")
}

fn read_folder_id(body: &Value) -> Option<String> {
    let trn = body.pointer("/data/trn").or_else(|| body.get("trn"))?;
    Some(trn.as_str()?.strip_prefix("trn:folder:")?.to_string())
}

impl Collection {
    pub async fn create_folder(
        &self,
        name: &str,
        playlist_uuid: Option<&str>,
    ) -> Result<(), CollectionError> {
        let trns = playlist_uuid.map(format_playlist_trn).unwrap_or_default();
        let request = async {
            let body = self
                .client
                .create_playlist_folder(ROOT_FOLDER_ID, name, &trns)
                .await?;
            Ok(body)
        };
        self.edit_library(request, |body| {
            let Some(id) = read_folder_id(body) else {
                return Ok(ItemChanges::default());
            };
            let last_modified = self.store.current_time()?;
            let mut changes = self.store.insert_folder_entry(
                ROOT_FOLDER_ID,
                &FolderEntry {
                    item: FolderItem::Folder(Folder {
                        id: id.clone(),
                        name: name.to_string(),
                        last_modified: last_modified.clone(),
                        number_of_items: 0,
                    }),
                    added_at: last_modified,
                },
            )?;
            if let Some(uuid) = playlist_uuid {
                let moved_items = self.store.move_playlist(uuid, &id)?;
                changes.updated_ids.extend(moved_items.updated_ids);
            }
            Ok(changes)
        })
        .await
        .map(|_| ())
    }

    pub async fn rename_folder(&self, folder_id: &str, name: &str) -> Result<(), CollectionError> {
        let trn = format_folder_trn(folder_id);
        let request = async { Ok(self.client.rename_playlist_folder(&trn, name).await?) };
        self.edit_library(request, |_| self.store.rename_folder(folder_id, name))
            .await
    }

    pub async fn delete_folder(&self, folder_id: &str) -> Result<(), CollectionError> {
        let trn = format_folder_trn(folder_id);
        let request = async { Ok(self.client.delete_playlist_folder(&trn).await?) };
        self.edit_library(request, |_| self.store.remove_folder_entry(folder_id))
            .await
    }

    pub async fn move_playlist(&self, uuid: &str, folder_id: &str) -> Result<(), CollectionError> {
        let trn = format_playlist_trn(uuid);
        let request = async { Ok(self.client.move_playlist_to_folder(folder_id, &trn).await?) };
        self.edit_library(request, |_| self.store.move_playlist(uuid, folder_id))
            .await
    }
}
