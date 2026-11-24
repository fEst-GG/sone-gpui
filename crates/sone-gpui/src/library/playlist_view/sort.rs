use gpui_kit::*;

use super::PlaylistView;
use crate::collection::Library;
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
        match self.sort {
            Some(sort) => sort.apply_by(&mut items, |(_, track)| track),
            None => items.sort_by_key(|(index, _)| *index),
        }
        (self.server_indices, self.tracks) = items.into_iter().unzip();
        self.refresh_matches();
    }

    pub(super) fn sort_by(&mut self, column: SortColumn, cx: &mut Context<Self>) {
        let sort = self.sort.unwrap_or_default().toggle(column);
        self.set_sort(Some(sort), cx);
        let key = self.sort_preference();
        let value = sort.to_value();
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
