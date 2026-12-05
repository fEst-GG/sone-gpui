use std::rc::Rc;

use gpui_kit::*;

use super::list::{build_cards, fetch_page, keep_focus_in_range, SavedList};
use crate::navigation::AppView;
use crate::pages::loading::PageError;
use crate::playback::Player;
use crate::save_for_later::SavedForLater;
use crate::tv::card_row::CardRow;
use crate::tv::focus::FocusRing;
use crate::tv::TvRequest;
use tidal_client::save_for_later::SavedItemsPage;

const MAX_CARDS: usize = 10;
const ID_PREFIX: &str = "tv-saved-row";

pub struct TvSavedRow {
    player: Entity<Player>,
    ring: FocusRing,
    page_scroll: ScrollHandle,
    saved: Entity<SavedForLater>,
    list: SavedList,
    cards: Option<CardRow>,
    is_loading: bool,
    _task: Option<Task<()>>,
    _observation: Subscription,
}

impl EventEmitter<TvRequest> for TvSavedRow {}

impl TvSavedRow {
    pub fn new(
        player: Entity<Player>,
        ring: FocusRing,
        page_scroll: ScrollHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let saved = SavedForLater::global(cx);
        saved.update(cx, |saved, cx| saved.load_if_missing(cx));
        let mut row = Self {
            player,
            ring,
            page_scroll,
            _observation: cx.observe(&saved, |row, _, cx| row.rebuild(cx)),
            saved,
            list: SavedList::default(),
            cards: None,
            is_loading: true,
            _task: None,
        };
        row._task = Some(fetch_page(None, cx, Self::apply));
        row
    }

    pub fn is_shown(&self) -> bool {
        self.cards.is_some()
    }

    pub fn is_loading(&self) -> bool {
        self.is_loading
    }

    fn apply(&mut self, result: Result<SavedItemsPage, PageError>, cx: &mut Context<Self>) {
        self.is_loading = false;
        match result {
            Ok(page) => self.list.absorb(page, &self.saved, cx),
            Err(error) => log::warn!("[tv] Save for Later failed to load: {}", error.message),
        }
        self.rebuild(cx);
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let present = self.list.list_present(self.saved.read(cx));
        let has_view_all = present.len() > MAX_CARDS || self.list.has_more();
        let visible = &present[..present.len().min(MAX_CARDS)];
        self.cards = build_cards(visible, true, cx).map(|cards| match has_view_all {
            true => cards.with_view_all(),
            false => cards,
        });
        let count = self
            .cards
            .as_ref()
            .map_or(0, |cards| cards.items().len() + usize::from(has_view_all));
        keep_focus_in_range(&self.ring, ID_PREFIX, count);
        cx.notify();
    }
}

impl Render for TvSavedRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(cards) = &self.cards else {
            return div();
        };
        let card_count = cards.items().len();
        let entity = cx.entity().downgrade();
        let on_press = Rc::new(move |index, cx: &mut App| {
            entity
                .update(cx, |row, cx| {
                    if index >= card_count {
                        cx.emit(TvRequest::Open(AppView::SaveForLater));
                    } else if let Some(cards) = &row.cards {
                        cards.activate(index, &row.player, cx);
                    }
                })
                .ok();
        });
        cards.render(
            &self.ring,
            ID_PREFIX,
            &self.page_scroll,
            false,
            on_press,
            cx,
        )
    }
}
