use gpui_kit::Context;
use serde_json::{json, Value};
use sone_store::{FolderItem, Playlist};

use super::Library;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecentKind {
    Playlists,
    Folders,
}

impl RecentKind {
    pub const MAX_COUNT: usize = 8;
    const ALL: [Self; 2] = [Self::Playlists, Self::Folders];

    fn preference_key(self) -> &'static str {
        match self {
            Self::Playlists => "recent-playlists",
            Self::Folders => "recent-folders",
        }
    }
}

fn read_ids(value: Option<Value>) -> Vec<String> {
    let ids = value.as_ref().and_then(Value::as_array);
    ids.into_iter()
        .flatten()
        .filter_map(|id| id.as_str().map(str::to_string))
        .collect()
}

impl Library {
    pub fn recent_ids(&self, kind: RecentKind) -> &[String] {
        self.recent_ids.get(&kind).map_or(&[], Vec::as_slice)
    }

    pub(super) fn restore_recents(&mut self, cx: &mut Context<Self>) {
        let collection = self.collection.clone();
        let read_task = cx.background_executor().spawn(async move {
            RecentKind::ALL.map(|kind| (kind, collection.store().preference(kind.preference_key())))
        });
        self._recents_task = Some(cx.spawn(async move |this, cx| {
            let results = read_task.await;
            this.update(cx, |this, _| {
                for (kind, result) in results {
                    match result {
                        Ok(value) => {
                            this.recent_ids.insert(kind, read_ids(value));
                        }
                        Err(e) => log::warn!("[library] {e}"),
                    }
                }
            })
            .ok();
        }));
    }

    pub(super) fn clear_recents(&mut self, cx: &mut Context<Self>) {
        self.recent_ids.clear();
        self._recents_task = None;
        let collection = self.collection.clone();
        cx.background_executor()
            .spawn(async move {
                for kind in RecentKind::ALL {
                    let result = collection
                        .store()
                        .set_preference(kind.preference_key(), &json!([]));
                    if let Err(e) = result {
                        log::warn!("[library] {e}");
                    }
                }
            })
            .detach();
    }

    pub fn push_recent(&mut self, kind: RecentKind, id: &str, cx: &mut Context<Self>) {
        let ids = self.recent_ids.entry(kind).or_default();
        ids.retain(|recent_id| recent_id != id);
        ids.insert(0, id.to_string());
        ids.truncate(RecentKind::MAX_COUNT);
        let value = json!(ids);
        let collection = self.collection.clone();
        cx.background_executor()
            .spawn(async move {
                let key = kind.preference_key();
                if let Err(e) = collection.store().set_preference(key, &value) {
                    log::warn!("[library] {e}");
                }
            })
            .detach();
        cx.notify();
    }

    pub fn list_own_playlists(&self, user_id: Option<u64>) -> Vec<Playlist> {
        let mut playlists: Vec<Playlist> = self
            .folders
            .values()
            .flat_map(|entries| entries.iter())
            .filter_map(|entry| match &entry.item {
                FolderItem::Playlist(playlist) => Some(playlist),
                FolderItem::Folder(_) => None,
            })
            .filter(|playlist| user_id.is_none() || playlist.creator_id == user_id)
            .cloned()
            .collect();
        playlists.sort_by(|a, b| b.last_modified.cmp(&a.last_modified));
        playlists
    }
}
