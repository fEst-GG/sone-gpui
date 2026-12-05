mod list;
mod row;

use std::rc::Rc;

use gpui_kit::*;
use tidal_client::save_for_later::SavedItemsPage;

use self::list::{build_cards, fetch_page, keep_focus_in_range, SavedList, TITLE};
pub use self::row::TvSavedRow;
use super::button::render_load_failure;
use super::card_row::{BottomDetector, CardRow, EDGE_PADDING_PX};
use super::focus::FocusRing;
use super::page::{render_empty_line, render_page_title};
use super::TvRequest;
use crate::appearance::DerivedTheme;
use crate::pages::loading::{LoadState, PageError};
use crate::playback::Player;
use crate::save_for_later::SavedForLater;

const ID_PREFIX: &str = "tv-saved";

pub struct TvSaveForLater {
    player: Entity<Player>,
    ring: FocusRing,
    scroll: ScrollHandle,
    saved: Entity<SavedForLater>,
    list: SavedList,
    cards: Option<CardRow>,
    state: LoadState<()>,
    is_fetching: bool,
    bottom_detector: BottomDetector,
    _task: Option<Task<()>>,
    _observation: Subscription,
}

impl EventEmitter<TvRequest> for TvSaveForLater {}

impl TvSaveForLater {
    pub fn new(player: Entity<Player>, ring: FocusRing, cx: &mut Context<Self>) -> Self {
        let saved = SavedForLater::global(cx);
        saved.update(cx, |saved, cx| saved.load_if_missing(cx));
        let mut screen = Self {
            player,
            ring,
            scroll: ScrollHandle::new(),
            _observation: cx.observe(&saved, |screen, _, cx| screen.rebuild(cx)),
            saved,
            list: SavedList::default(),
            cards: None,
            state: LoadState::Loading,
            is_fetching: false,
            bottom_detector: BottomDetector::default(),
            _task: None,
        };
        screen.fetch(None, cx);
        screen
    }

    #[cfg(test)]
    pub fn cards(&self) -> Option<&CardRow> {
        self.cards.as_ref()
    }

    fn fetch(&mut self, cursor: Option<String>, cx: &mut Context<Self>) {
        if self.is_fetching {
            return;
        }
        self.is_fetching = true;
        let is_first = cursor.is_none();
        self._task = Some(fetch_page(cursor, cx, move |screen, result, cx| {
            screen.apply(is_first, result, cx)
        }));
    }

    fn apply(
        &mut self,
        is_first: bool,
        result: Result<SavedItemsPage, PageError>,
        cx: &mut Context<Self>,
    ) {
        self.is_fetching = false;
        self.bottom_detector.reset();
        match result {
            Ok(page) => {
                self.list.absorb(page, &self.saved, cx);
                if is_first {
                    self.state = LoadState::Ready(());
                }
            }
            Err(error) => {
                log::warn!("[tv] Save for Later failed to load: {}", error.message);
                self.list.clear_cursor();
                if is_first {
                    self.state = LoadState::Failed(error);
                }
            }
        }
        self.rebuild(cx);
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self.list.clear();
        self.cards = None;
        self.fetch(None, cx);
        cx.notify();
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let present = self.list.list_present(self.saved.read(cx));
        self.cards = build_cards(&present, false, cx);
        let count = self.cards.as_ref().map_or(0, |cards| cards.items().len());
        keep_focus_in_range(&self.ring, ID_PREFIX, count);
        cx.notify();
    }

    fn should_load_more(&mut self, cx: &mut Context<Self>) -> bool {
        let is_idle = self.list.has_more() && !self.is_fetching;
        if !is_idle || !matches!(self.state, LoadState::Ready(())) {
            return false;
        }
        self.cards.is_none() || self.bottom_detector.is_reached(&self.scroll, cx)
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        if let Some(cursor) = self.list.next_cursor() {
            self.fetch(Some(cursor), cx);
        }
    }
}

impl Render for TvSaveForLater {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.should_load_more(cx) {
            cx.defer_in(window, |screen, _, cx| screen.load_more(cx));
        }
        let theme = *DerivedTheme::global(cx);
        let entity = cx.entity().downgrade();
        let body = match (&self.state, &self.cards) {
            (LoadState::Loading, _) => div(),
            (LoadState::Failed(error), _) => {
                render_load_failure(&self.ring, &error.message, &theme, move |cx| {
                    entity.update(cx, |screen, cx| screen.retry(cx)).ok();
                })
            }
            (LoadState::Ready(()), None) if self.list.has_more() => div(),
            (LoadState::Ready(()), None) => render_empty_line(&theme),
            (LoadState::Ready(()), Some(cards)) => {
                let on_press = Rc::new(move |index, cx: &mut App| {
                    entity
                        .update(cx, |screen, cx| {
                            if let Some(cards) = &screen.cards {
                                cards.activate(index, &screen.player, cx);
                            }
                        })
                        .ok();
                });
                cards.render_grid(&self.ring, ID_PREFIX, &self.scroll, on_press, cx)
            }
        };
        div()
            .id("tv-save-for-later")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(render_page_title(TITLE.into()))
            .child(body)
    }
}
