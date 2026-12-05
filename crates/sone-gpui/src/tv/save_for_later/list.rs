use std::collections::HashSet;

use gpui_kit::*;
use tidal_client::save_for_later::{SavedItem, SavedItemsPage};

use crate::backend::AppState;
use crate::pages::loading::PageError;
use crate::playback::PlaybackSource;
use crate::save_for_later::SavedForLater;
use crate::tv::card_row::CardRow;
use crate::tv::focus::FocusRing;

pub const TITLE: &str = "Save for Later";

#[derive(Default)]
pub struct SavedList {
    items: Vec<SavedItem>,
    next_cursor: Option<String>,
}

impl SavedList {
    pub fn has_more(&self) -> bool {
        self.next_cursor.is_some()
    }

    pub fn next_cursor(&self) -> Option<String> {
        self.next_cursor.clone()
    }

    pub fn clear_cursor(&mut self) {
        self.next_cursor = None;
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.next_cursor = None;
    }

    pub fn absorb(&mut self, page: SavedItemsPage, saved: &Entity<SavedForLater>, cx: &mut App) {
        let references: Vec<_> = page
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
        saved.update(cx, |saved, cx| {
            saved.note_present(references, cx);
            saved.load_if_missing(cx);
        });
        self.next_cursor = page.next_cursor;
    }

    pub fn list_present(&self, saved: &SavedForLater) -> Vec<&SavedItem> {
        self.items
            .iter()
            .filter(|item| !saved.is_loaded() || saved.is_saved(&item.reference))
            .collect()
    }
}

pub fn fetch_page<V: 'static>(
    cursor: Option<String>,
    cx: &mut Context<V>,
    apply: impl FnOnce(&mut V, Result<SavedItemsPage, PageError>, &mut Context<V>) + 'static,
) -> Task<()> {
    let state = AppState::global(cx);
    let client = state.tidal_client.clone();
    let response =
        state.spawn(async move { client.get_save_for_later_page(cursor.as_deref()).await });
    cx.spawn(async move |this, cx| {
        let result = response
            .await
            .map_err(PageError::from)
            .and_then(|result| result.map_err(PageError::from));
        this.update(cx, |this, cx| apply(this, result, cx)).ok();
    })
}

pub fn build_cards(items: &[&SavedItem], is_title_shown: bool, cx: &App) -> Option<CardRow> {
    let raw_items = items.iter().map(|item| item.raw.clone()).collect();
    let source = PlaybackSource {
        kind: "save-for-later".into(),
        id: "save-for-later".into(),
        name: TITLE.into(),
    };
    CardRow::new(TITLE, None, raw_items, is_title_shown, cx).map(|cards| {
        cards
            .with_eyebrows(items.iter().map(|item| item.kind.eyebrow()))
            .with_source(source)
    })
}

pub fn keep_focus_in_range(ring: &FocusRing, prefix: &str, count: usize) {
    let Some(index) = ring.current().and_then(|id| {
        id.strip_prefix(prefix)?
            .strip_prefix('-')?
            .parse::<usize>()
            .ok()
    }) else {
        return;
    };
    if index >= count {
        ring.focus(
            count
                .checked_sub(1)
                .map(|last| format!("{prefix}-{last}").into()),
        );
    }
}
