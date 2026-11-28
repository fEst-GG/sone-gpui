use gpui_kit::*;
use tokio::sync::oneshot;

use super::{FavoritesView, TRACKS_SOURCE_ID};
use crate::collection::Library;
use crate::library::sort_menu::SortChoice;
use crate::library::track_sort::{SortColumn, TrackSort};

pub(super) const SORT_PREFERENCE: &str = "track-sort-favorites";

impl FavoritesView {
    pub(super) fn sort_by(&mut self, column: SortColumn, cx: &mut Context<Self>) {
        self.apply_sort(self.sort.toggle(column), cx);
    }

    pub(super) fn choose_sort(&mut self, choice: SortChoice, cx: &mut Context<Self>) {
        match choice {
            SortChoice::Order => self.restore_order(cx),
            SortChoice::Column(column) => self.sort_by(column, cx),
        }
    }

    pub(super) fn restore_order(&mut self, cx: &mut Context<Self>) {
        self.apply_sort(TrackSort::default(), cx);
    }

    fn apply_sort(&mut self, sort: TrackSort, cx: &mut Context<Self>) {
        self._sort_task = None;
        self.set_sort(sort, cx);
        let order = self.tracks.tracks.clone();
        self.player.update(cx, |player, cx| {
            player.follow_source_order("favorites", TRACKS_SOURCE_ID, &order, cx)
        });
        let value = sort.to_value();
        let collection = Library::global(cx).read(cx).collection().clone();
        let (save_signal, save) = oneshot::channel();
        let previous_save = self.last_sort_save.replace(save);
        cx.background_executor()
            .spawn(async move {
                if let Some(previous_save) = previous_save {
                    previous_save.await.ok();
                }
                if let Err(e) = collection.store().set_preference(SORT_PREFERENCE, &value) {
                    log::warn!("[favorites] {e}");
                }
                save_signal.send(()).ok();
            })
            .detach();
    }

    fn set_sort(&mut self, sort: TrackSort, cx: &mut Context<Self>) {
        self.sort = sort;
        sort.apply(&mut self.tracks.tracks);
        self.update_matches(cx);
    }

    pub(super) fn restore_sort(&mut self, cx: &mut Context<Self>) {
        let collection = Library::global(cx).read(cx).collection().clone();
        let read_task = cx
            .background_executor()
            .spawn(async move { collection.store().preference(SORT_PREFERENCE) });
        self._sort_task = Some(cx.spawn(async move |this, cx| {
            let result = read_task.await;
            this.update(cx, |this, cx| match result {
                Ok(value) => {
                    if let Some(sort) = value.as_ref().and_then(TrackSort::from_value) {
                        this.set_sort(sort, cx);
                    }
                }
                Err(e) => log::warn!("[favorites] {e}"),
            })
            .ok();
        }));
    }
}
