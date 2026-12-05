use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;
use sone_store::FolderItem;
use tidal_client::tidal_api::FavoriteKind;

use super::button::{render_button, ButtonStyle};
use super::card_row::{CardRow, EDGE_PADDING_PX};
use super::focus::FocusRing;
use super::page::{render_empty_line, render_page_title};
use super::save_for_later::TvSavedRow;
use super::TvRequest;
use crate::appearance::DerivedTheme;
use crate::collection::Library;
use crate::navigation::{AppView, LibraryFilter};
use crate::pages::library_all::read_entry;
use crate::playback::Player;

struct LibraryRow {
    filter: LibraryFilter,
    cards: CardRow,
}

pub struct TvCollection {
    player: Entity<Player>,
    ring: FocusRing,
    scroll: ScrollHandle,
    rows: Vec<LibraryRow>,
    saved_row: Entity<TvSavedRow>,
    is_loading: bool,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<TvRequest> for TvCollection {}

impl TvCollection {
    pub fn new(player: Entity<Player>, ring: FocusRing, cx: &mut Context<Self>) -> Self {
        let library = Library::global(cx);
        let scroll = ScrollHandle::new();
        let saved_row =
            cx.new(|cx| TvSavedRow::new(player.clone(), ring.clone(), scroll.clone(), cx));
        let subscriptions = [
            cx.observe(&library, |collection, _, cx| collection.rebuild(cx)),
            cx.observe(&saved_row, |_, _, cx| cx.notify()),
            cx.subscribe(&saved_row, |_, _, request: &TvRequest, cx| match request {
                TvRequest::Open(view) => cx.emit(TvRequest::Open(view.clone())),
                TvRequest::ShowNowPlaying => cx.emit(TvRequest::ShowNowPlaying),
                TvRequest::ShowHome => cx.emit(TvRequest::ShowHome),
            }),
        ];
        let mut collection = Self {
            player,
            ring,
            scroll,
            rows: Vec::new(),
            saved_row,
            is_loading: false,
            _subscriptions: subscriptions,
        };
        collection.rebuild(cx);
        collection
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let library = Library::global(cx).read(cx);
        self.is_loading = library.is_loading();
        let mut previous_rows = std::mem::take(&mut self.rows);
        self.rows = collect_sections(library)
            .into_iter()
            .filter_map(|(filter, section_type, items)| {
                let kept_row = previous_rows
                    .iter()
                    .position(|row| row.filter == filter && row.cards.items() == items.as_slice())
                    .map(|index| previous_rows.swap_remove(index));
                if kept_row.is_some() {
                    return kept_row;
                }
                let cards = CardRow::new(filter.label(), Some(section_type), items, true, cx)?;
                Some(LibraryRow { filter, cards })
            })
            .collect();
        cx.notify();
    }
    fn render_actions(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let build_button = |id: &'static str, label: SharedString, view: AppView, style| {
            let entity = cx.entity().downgrade();
            render_button(&self.ring, id, None, Some(label), style, theme)
                .group("tv-collection-actions")
                .scroller(&self.scroll)
                .with_default(id == "tv-collection-loved")
                .on_press(move |_, cx| {
                    let view = view.clone();
                    entity
                        .update(cx, |_, cx| cx.emit(TvRequest::Open(view)))
                        .ok();
                })
        };
        div()
            .px(px(EDGE_PADDING_PX))
            .flex()
            .gap_4()
            .child(build_button(
                "tv-collection-loved",
                AppView::Favorites.title(),
                AppView::Favorites,
                ButtonStyle::Primary,
            ))
            .child(build_button(
                "tv-collection-profile",
                AppView::Profile.title(),
                AppView::Profile,
                ButtonStyle::Plain,
            ))
    }
}

fn collect_sections(library: &Library) -> Vec<(LibraryFilter, &'static str, Vec<Value>)> {
    let playlists: Vec<Value> = library
        .root_entries()
        .iter()
        .filter(|entry| matches!(entry.item, FolderItem::Playlist(_)))
        .map(read_entry)
        .collect();
    let favorites = |kind| -> Vec<Value> {
        library
            .favorites(kind)
            .iter()
            .map(|favorite| favorite.item.clone())
            .collect()
    };
    let sections = [
        (LibraryFilter::Playlists, "PLAYLIST_LIST", playlists),
        (
            LibraryFilter::Albums,
            "ALBUM_LIST",
            favorites(FavoriteKind::Album),
        ),
        (
            LibraryFilter::Artists,
            "ARTIST_LIST",
            favorites(FavoriteKind::Artist),
        ),
        (
            LibraryFilter::Mixes,
            "MIX_LIST",
            favorites(FavoriteKind::Mix),
        ),
    ];
    sections.into()
}

impl Render for TvCollection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let actions = self.render_actions(&theme, cx);
        let rows = self.rows.iter().map(|row| {
            let entity = cx.entity().downgrade();
            let filter = row.filter;
            let on_press = Rc::new(move |index, cx: &mut App| {
                entity
                    .update(cx, |collection, cx| {
                        let row = collection.rows.iter().find(|row| row.filter == filter);
                        if let Some(row) = row {
                            row.cards.activate(index, &collection.player, cx);
                        }
                    })
                    .ok();
            });
            let prefix = format!("tv-collection-{}", filter.label().to_lowercase());
            row.cards
                .render(&self.ring, &prefix, &self.scroll, false, on_press, cx)
        });
        let is_empty = self.rows.is_empty()
            && !self.is_loading
            && !self.saved_row.read(cx).is_shown()
            && !self.saved_row.read(cx).is_loading();
        div()
            .id("tv-collection")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(render_page_title(AppView::Library.title()))
            .child(actions)
            .when(is_empty, |this| this.child(render_empty_line(&theme)))
            .children(rows)
            .child(self.saved_row.clone())
    }
}
