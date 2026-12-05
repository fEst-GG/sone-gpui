mod cards;
#[cfg(test)]
mod tests;
mod view;

use std::collections::HashSet;

use gpui_kit::*;
use serde_json::Value;
use tidal_client::save_for_later::{SavedItem, SavedItemsPage, SavedKind};

use super::item::{self, ItemAction};
use super::loading::{LoadState, PageError};
use super::measure::MeasuredWidth;
use super::play::{parse_tracks, play_tracks};
use super::PageScroll;
use crate::backend::AppState;
use crate::collection::show_failure;
use crate::menu::truncate_label;
use crate::navigation::ViewSelected;
use crate::playback::{PlaybackSource, Player};
use crate::save_for_later::SavedForLater;
use crate::toast::{ToastKind, Toaster};
use crate::video::VideoPlayer;

const LOAD_MORE_DISTANCE: f32 = 200.;

pub struct SaveForLaterView {
    items: Vec<SavedItem>,
    filter: Option<SavedKind>,
    next_cursor: Option<String>,
    state: LoadState<()>,
    is_fetching: bool,
    saved: Entity<SavedForLater>,
    player: Entity<Player>,
    scroll: PageScroll,
    width: MeasuredWidth,
    _tasks: Vec<Task<()>>,
    _saved_observation: Subscription,
}

impl EventEmitter<ViewSelected> for SaveForLaterView {}

impl SaveForLaterView {
    pub fn new(player: Entity<Player>, scroll: PageScroll, cx: &mut Context<Self>) -> Self {
        let saved = SavedForLater::global(cx);
        saved.update(cx, |saved, cx| saved.load_if_missing(cx));
        let mut view = Self {
            items: Vec::new(),
            filter: None,
            next_cursor: None,
            state: LoadState::Loading,
            is_fetching: false,
            _saved_observation: cx.observe(&saved, |_, _, cx| cx.notify()),
            saved,
            player,
            scroll,
            width: MeasuredWidth::default(),
            _tasks: Vec::new(),
        };
        view.fetch(None, cx);
        view
    }

    fn has_more(&self) -> bool {
        self.next_cursor.is_some()
    }

    fn fetch(&mut self, cursor: Option<String>, cx: &mut Context<Self>) {
        if self.is_fetching {
            return;
        }
        self.is_fetching = true;
        let is_first = cursor.is_none();
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let response =
            state.spawn(async move { client.get_save_for_later_page(cursor.as_deref()).await });
        let task = cx.spawn(async move |this, cx| {
            let result = response
                .await
                .map_err(PageError::from)
                .and_then(|result| result.map_err(PageError::from));
            this.update(cx, |this, cx| this.apply_page(is_first, result, cx))
                .ok();
        });
        self._tasks.push(task);
        cx.notify();
    }

    fn apply_page(
        &mut self,
        is_first: bool,
        result: Result<SavedItemsPage, PageError>,
        cx: &mut Context<Self>,
    ) {
        self.is_fetching = false;
        match result {
            Ok(page) => {
                let refs: Vec<_> = page
                    .items
                    .iter()
                    .map(|item| item.reference.clone())
                    .collect();
                let mut seen: HashSet<_> = self.items.iter().map(|i| i.reference.clone()).collect();
                self.items.extend(
                    page.items
                        .into_iter()
                        .filter(|item| seen.insert(item.reference.clone())),
                );
                self.saved.update(cx, |saved, cx| {
                    saved.note_present(refs, cx);
                    saved.load_if_missing(cx);
                });
                self.next_cursor = page.next_cursor;
                if is_first {
                    self.state = LoadState::Ready(());
                }
            }
            Err(error) => {
                log::warn!("[save-for-later] a page failed to load: {}", error.message);
                self.next_cursor = None;
                if is_first {
                    self.state = LoadState::Failed(error);
                }
            }
        }
        cx.notify();
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self.items.clear();
        self.fetch(None, cx);
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        if let Some(cursor) = self.next_cursor.clone() {
            self.fetch(Some(cursor), cx);
        }
    }

    fn set_filter(&mut self, filter: Option<SavedKind>, cx: &mut Context<Self>) {
        self.filter = filter;
        cx.notify();
    }

    fn list_present(&self, cx: &App) -> Vec<&SavedItem> {
        let saved = self.saved.read(cx);
        self.items
            .iter()
            .filter(|item| !saved.is_loaded() || saved.is_saved(&item.reference))
            .collect()
    }

    fn list_visible<'a>(&self, present: &[&'a SavedItem]) -> Vec<&'a SavedItem> {
        present
            .iter()
            .copied()
            .filter(|item| self.filter.is_none_or(|filter| item.kind == filter))
            .collect()
    }

    fn activate(&mut self, item: &SavedItem, visible: &[Value], cx: &mut Context<Self>) {
        match item::resolve_action(&item.raw, None) {
            ItemAction::Open(view) => cx.emit(ViewSelected(view)),
            ItemAction::PlayVideo => VideoPlayer::open_item(&item.raw, cx),
            ItemAction::PlayTrack => self.play_track(&item.raw, visible, cx),
            ItemAction::OpenUrl(_) | ItemAction::None => {}
        }
    }

    fn play_track(&mut self, track: &Value, tracks: &[Value], cx: &mut Context<Self>) {
        let source = PlaybackSource {
            kind: "save-for-later".into(),
            id: "save-for-later".into(),
            name: "Save for Later".into(),
        };
        let start_id = track.get("id").and_then(Value::as_u64);
        play_tracks(&self.player, parse_tracks(tracks), start_id, source, cx);
    }

    fn remove(&mut self, item: &SavedItem, cx: &mut Context<Self>) {
        let label = truncate_label(&item::title(&item.raw));
        let change = self.saved.update(cx, |saved, cx| {
            saved.set_saved(item.reference.clone(), false, cx)
        });
        let reference = item.reference.clone();
        cx.spawn(async move |this, cx| match change.await {
            Ok(()) => {
                this.update(cx, |this, cx| {
                    this.items.retain(|item| item.reference != reference);
                    cx.notify();
                })
                .ok();
                cx.update(|cx| {
                    Toaster::show(
                        format!("Removed \"{label}\" from Save for Later"),
                        ToastKind::Success,
                        cx,
                    )
                })
            }
            Err(kind) => cx.update(|cx| show_failure(kind, "Failed to update Save for Later", cx)),
        })
        .detach();
    }
}
