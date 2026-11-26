use gpui_kit::Context;
use serde_json::{json, Value};
use sone_store::FolderItem;
use tidal_client::tidal_api::FavoriteKind;

use super::Library;

const PINS_PREFERENCE: &str = "sidebar-pins";

impl Library {
    pub fn pinned_keys(&self) -> &[String] {
        &self.pinned_keys
    }

    pub fn is_pinned(&self, key: &str) -> bool {
        self.pinned_keys.iter().any(|pinned| pinned == key)
    }

    pub fn can_pin(&self, key: &str) -> bool {
        let Some((kind, id)) = key.split_once('-') else {
            return false;
        };
        let is_favorite = |kind| self.is_favorite(kind, id);
        match kind {
            "album" => is_favorite(FavoriteKind::Album),
            "artist" => is_favorite(FavoriteKind::Artist),
            "mix" => is_favorite(FavoriteKind::Mix),
            "playlist" | "folder" => self.root_entries().iter().any(|entry| {
                let entry_kind = match entry.item {
                    FolderItem::Folder(_) => "folder",
                    FolderItem::Playlist(_) => "playlist",
                };
                entry_kind == kind && entry.item.id() == id
            }),
            _ => false,
        }
    }

    pub(super) fn restore_pins(&mut self, cx: &mut Context<Self>) {
        let collection = self.collection.clone();
        let read_task = cx
            .background_executor()
            .spawn(async move { collection.store().preference(PINS_PREFERENCE) });
        self._pins_task = Some(cx.spawn(async move |this, cx| {
            let result = read_task.await;
            this.update(cx, |this, cx| match result {
                Ok(_) if this.is_pins_edited => {}
                Ok(value) => {
                    let keys = value.as_ref().and_then(Value::as_array);
                    this.pinned_keys = keys
                        .into_iter()
                        .flatten()
                        .filter_map(|key| key.as_str().map(str::to_string))
                        .collect();
                    cx.notify();
                }
                Err(e) => log::warn!("[library] {e}"),
            })
            .ok();
        }));
    }

    pub(super) fn clear_pins(&mut self, cx: &mut Context<Self>) {
        self.pinned_keys.clear();
        self._pins_task = None;
        self.store_pins(cx);
    }

    pub fn toggle_pin(&mut self, key: &str, cx: &mut Context<Self>) {
        match self.is_pinned(key) {
            true => self.pinned_keys.retain(|pinned| pinned != key),
            false => self.pinned_keys.insert(0, key.to_string()),
        }
        self.store_pins(cx);
    }

    pub fn move_pin(&mut self, key: &str, target: &str, cx: &mut Context<Self>) {
        let position =
            |keys: &[String], wanted: &str| keys.iter().position(|pinned| pinned == wanted);
        let (Some(from), Some(to)) = (
            position(&self.pinned_keys, key),
            position(&self.pinned_keys, target),
        ) else {
            return;
        };
        if from == to {
            return;
        }
        let moved = self.pinned_keys.remove(from);
        self.pinned_keys.insert(to, moved);
        self.store_pins(cx);
    }

    fn store_pins(&mut self, cx: &mut Context<Self>) {
        self.is_pins_edited = true;
        let value = json!(self.pinned_keys);
        let collection = self.collection.clone();
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = collection.store().set_preference(PINS_PREFERENCE, &value) {
                    log::warn!("[library] {e}");
                }
            })
            .detach();
        cx.notify();
    }
}
