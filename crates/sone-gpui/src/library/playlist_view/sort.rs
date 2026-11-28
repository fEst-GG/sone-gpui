use gpui_kit::*;
use serde_json::Value;

use super::PlaylistView;
use crate::collection::Library;
use crate::library::sort_menu::SortChoice;
use crate::library::track_sort::{SortColumn, TrackSort};

impl PlaylistView {
    fn sort_preference(&self) -> String {
        format!("track-sort-playlist-{}", self.playlist.uuid)
    }

    pub(super) fn arrange(&mut self) {
        let mut items: Vec<_> = std::mem::take(&mut self.server_indices)
            .into_iter()
            .zip(std::mem::take(&mut self.tracks))
            .collect();
        items.sort_by_key(|(index, _)| *index);
        if let Some(sort) = self.sort {
            sort.apply_by(&mut items, |(_, track)| track);
        }
        (self.server_indices, self.tracks) = items.into_iter().unzip();
        self.refresh_matches();
    }

    pub(super) fn sort_by(&mut self, column: SortColumn, cx: &mut Context<Self>) {
        let sort = self.sort.unwrap_or_default().toggle(column);
        self.apply_sort(Some(sort), cx);
    }

    pub(super) fn choose_sort(&mut self, choice: SortChoice, cx: &mut Context<Self>) {
        match choice {
            SortChoice::Order => self.restore_order(cx),
            SortChoice::Column(column) => self.sort_by(column, cx),
        }
    }

    pub(super) fn restore_order(&mut self, cx: &mut Context<Self>) {
        self.apply_sort(None, cx);
    }

    fn apply_sort(&mut self, sort: Option<TrackSort>, cx: &mut Context<Self>) {
        self.set_sort(sort, cx);
        let uuid = self.playlist.uuid.clone();
        let tracks = self.tracks.clone();
        self.player.update(cx, |player, cx| {
            player.follow_source_order("playlist", &uuid, &tracks, cx)
        });
        let key = self.sort_preference();
        let value = sort.map_or(Value::Null, TrackSort::to_value);
        let collection = Library::global(cx).read(cx).collection().clone();
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = collection.store().set_preference(&key, &value) {
                    log::warn!("[playlist] {e}");
                }
            })
            .detach();
    }

    fn set_sort(&mut self, sort: Option<TrackSort>, cx: &mut Context<Self>) {
        self.sort = sort;
        self.arrange();
        cx.notify();
    }

    pub(super) fn restore_sort(&mut self, cx: &mut Context<Self>) {
        let key = self.sort_preference();
        let collection = Library::global(cx).read(cx).collection().clone();
        let read_task = cx
            .background_executor()
            .spawn(async move { collection.store().preference(&key) });
        self._sort_task = Some(cx.spawn(async move |this, cx| {
            let result = read_task.await;
            this.update(cx, |this, cx| match result {
                Ok(value) => {
                    let sort = value
                        .as_ref()
                        .and_then(TrackSort::from_value)
                        .filter(|sort| sort.column != SortColumn::Date || this.is_user_playlist);
                    if let Some(sort) = sort.filter(|_| this.sort.is_none()) {
                        this.set_sort(Some(sort), cx);
                    }
                }
                Err(e) => log::warn!("[playlist] {e}"),
            })
            .ok();
        }));
    }
}
