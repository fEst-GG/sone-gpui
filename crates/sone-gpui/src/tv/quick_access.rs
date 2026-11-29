use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::card_row::{CardPressHandler, CardRow, EDGE_PADDING_PX};
use super::focus::{FocusRing, FocusTarget};
use super::TvRequest;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::navigation::AppView;
use crate::pages::item;
use crate::playback::Player;

const MAX_SHORTCUTS: usize = 7;
const TILE_HEIGHT_PX: f32 = 80.;

pub struct QuickAccess {
    row: Option<CardRow>,
}

impl QuickAccess {
    pub fn new(title: &str, items: &[Value], cx: &App) -> Self {
        let items = items
            .iter()
            .filter(|candidate| !item::is_my_tracks(candidate))
            .take(MAX_SHORTCUTS)
            .cloned()
            .collect();
        Self {
            row: CardRow::new(title, Some("SHORTCUT_LIST"), items, false, cx),
        }
    }

    pub fn activate<V: EventEmitter<TvRequest>>(
        &self,
        index: usize,
        player: &Entity<Player>,
        cx: &mut Context<V>,
    ) {
        match (index.checked_sub(1), &self.row) {
            (Some(index), Some(row)) => row.activate(index, player, cx),
            (Some(_), None) => {}
            (None, _) => cx.emit(TvRequest::Open(AppView::Favorites)),
        }
    }

    pub fn render(
        &self,
        ring: &FocusRing,
        page_scroll: &ScrollHandle,
        on_press: CardPressHandler,
        theme: &DerivedTheme,
    ) -> Div {
        let loved_tracks = (None, AppView::Favorites.title(), true);
        let shortcuts = self
            .row
            .iter()
            .flat_map(|row| row.cards())
            .map(|card| (card.image.clone(), card.title.clone(), false));
        let tiles = std::iter::once(loved_tracks)
            .chain(shortcuts)
            .enumerate()
            .map(|(index, (image, title, is_loved_tracks))| {
                let on_press = on_press.clone();
                let content = render_tile(image, title, is_loved_tracks, theme);
                FocusTarget::new(ring, format!("tv-quick-{index}"), content)
                    .group("tv-quick")
                    .scroller(page_scroll)
                    .with_default(index == 0)
                    .on_press(move |_, cx| on_press(index, cx))
            });
        div()
            .px(px(EDGE_PADDING_PX))
            .flex()
            .flex_wrap()
            .gap_4()
            .children(tiles.map(|tile| div().w(relative(0.31)).child(tile)))
    }
}

fn render_tile(
    image: Option<SharedString>,
    title: SharedString,
    is_loved_tracks: bool,
    theme: &DerivedTheme,
) -> Div {
    div()
        .h(px(TILE_HEIGHT_PX))
        .flex()
        .items_center()
        .gap_4()
        .rounded(px(8.))
        .overflow_hidden()
        .bg(theme.bg_surface)
        .child(
            div()
                .size(px(TILE_HEIGHT_PX))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.bg_surface_hover)
                .when(is_loved_tracks, |this| {
                    this.bg(theme.accent).child(
                        svg()
                            .path("icons/heart.svg")
                            .size(px(32.))
                            .text_color(theme.on_accent),
                    )
                })
                .when(!is_loved_tracks, |this| {
                    this.child(TidalImage::new(image, ImageKind::Album))
                }),
        )
        .child(
            div()
                .min_w_0()
                .pr_4()
                .text_size(px(18.))
                .font_weight(TypeRole::BodyLarge.emphasized_weight())
                .truncate()
                .child(title),
        )
}
