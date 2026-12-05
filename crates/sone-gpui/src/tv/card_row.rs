use std::rc::Rc;

use gpui_kit::*;
use serde_json::Value;

use super::focus::{FocusRing, FocusTarget};
use super::TvRequest;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::pages::cards::{card_content, CardOptions};
use crate::pages::item::{self, ItemAction};
use crate::pages::media_card::{CardContent, CardShape};
use crate::pages::menu_target::build_menu_target;
use crate::pages::play::{find_start_index, play_tracks};
use crate::pages::PageScroll;
use crate::pages::{collect_row_tracks, play_row_track, resolve_section_hint, CurrentUser};
use crate::playback::{PlaybackSource, Player};
use crate::video::VideoPlayer;

const CARD_HEIGHT_PX: f32 = 200.;
const CARD_GAP_PX: f32 = 24.;
pub const EDGE_PADDING_PX: f32 = 48.;

const LOAD_MORE_DISTANCE_PX: f32 = 600.;

pub type CardPressHandler = Rc<dyn Fn(usize, &mut App)>;

pub struct CardRow {
    title: SharedString,
    is_title_shown: bool,
    hint: Option<String>,
    items: Vec<Value>,
    cards: Vec<CardContent>,
    source: Option<PlaybackSource>,
    has_view_all: bool,
    scroll: ScrollHandle,
}

impl CardRow {
    pub fn new(
        title: &str,
        section_type: Option<&str>,
        items: Vec<Value>,
        is_title_shown: bool,
        cx: &App,
    ) -> Option<Self> {
        if items.is_empty() {
            return None;
        }
        let options = CardOptions {
            user_id: cx.try_global::<CurrentUser>().and_then(|user| user.0),
            subtitle: None,
            is_explicit_shown: true,
        };
        let hint = resolve_section_hint(section_type, &items);
        let cards = items
            .iter()
            .map(|item| card_content(item, hint.as_deref(), &options))
            .collect();
        Some(Self {
            title: title.to_string().into(),
            is_title_shown,
            hint,
            items,
            cards,
            source: None,
            has_view_all: false,
            scroll: ScrollHandle::new(),
        })
    }

    pub fn with_eyebrows(mut self, eyebrows: impl IntoIterator<Item = &'static str>) -> Self {
        for (card, eyebrow) in self.cards.iter_mut().zip(eyebrows) {
            card.eyebrow = Some(eyebrow.into());
        }
        self
    }

    pub fn with_source(mut self, source: PlaybackSource) -> Self {
        self.source = Some(source);
        self
    }

    pub fn with_view_all(mut self) -> Self {
        self.has_view_all = true;
        self
    }

    pub fn items(&self) -> &[Value] {
        &self.items
    }

    pub fn cards(&self) -> &[CardContent] {
        &self.cards
    }

    pub fn activate<V: EventEmitter<TvRequest>>(
        &self,
        index: usize,
        player: &Entity<Player>,
        cx: &mut Context<V>,
    ) {
        let Some(item) = self.items.get(index) else {
            return;
        };
        let hint = self.hint.as_deref();
        match item::resolve_action(item, hint) {
            ItemAction::Open(view) => cx.emit(TvRequest::Open(view)),
            ItemAction::OpenUrl(url) => cx.open_url(&url),
            ItemAction::PlayTrack => {
                let start_id = item.get("id").and_then(Value::as_u64);
                let tracks = collect_row_tracks(&self.items, hint);
                if find_start_index(&tracks, start_id).is_none() {
                    return;
                }
                match &self.source {
                    Some(source) => play_tracks(player, tracks, start_id, source.clone(), cx),
                    None => play_row_track(player, &self.title, &self.items, hint, item, cx),
                }
                cx.emit(TvRequest::ShowNowPlaying);
            }
            ItemAction::PlayVideo => VideoPlayer::open_item(item, cx),
            ItemAction::None => {}
        }
    }

    fn render_targets(
        &self,
        ring: &FocusRing,
        id_prefix: &str,
        page_scroll: &ScrollHandle,
        is_default: bool,
        on_press: CardPressHandler,
        cx: &App,
    ) -> Vec<FocusTarget> {
        let theme = DerivedTheme::global(cx);
        let mut targets: Vec<FocusTarget> = self
            .cards
            .iter()
            .enumerate()
            .map(|(index, card)| {
                let on_press = on_press.clone();
                FocusTarget::new(
                    ring,
                    format!("{id_prefix}-{index}"),
                    render_card(card, theme),
                )
                .menu(build_menu_target(
                    &self.items[index],
                    self.hint.as_deref(),
                    cx,
                ))
                .with_default(is_default && index == 0)
                .on_press(move |_, cx| on_press(index, cx))
            })
            .collect();
        if self.has_view_all {
            let index = self.cards.len();
            targets.push(
                FocusTarget::new(ring, format!("{id_prefix}-{index}"), render_view_all(theme))
                    .on_press(move |_, cx| on_press(index, cx)),
            );
        }
        targets
            .into_iter()
            .map(|target| {
                target
                    .group(id_prefix.to_string())
                    .with_group_memory()
                    .scroller(&self.scroll)
                    .scroller(page_scroll)
            })
            .collect()
    }

    fn render_title(&self) -> Option<Div> {
        (self.is_title_shown && !self.title.is_empty()).then(|| {
            div()
                .px(px(EDGE_PADDING_PX))
                .text_size(px(26.))
                .font_weight(TypeRole::TitleLarge.emphasized_weight())
                .child(self.title.clone())
        })
    }

    pub fn render(
        &self,
        ring: &FocusRing,
        id_prefix: &str,
        page_scroll: &ScrollHandle,
        is_default: bool,
        on_press: CardPressHandler,
        cx: &App,
    ) -> Div {
        let targets = self.render_targets(ring, id_prefix, page_scroll, is_default, on_press, cx);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .children(self.render_title())
            .child(
                div()
                    .id(SharedString::from(format!("{id_prefix}-row")))
                    .overflow_x_scroll()
                    .track_scroll(&self.scroll)
                    .px(px(EDGE_PADDING_PX))
                    .py_2()
                    .flex()
                    .gap(px(CARD_GAP_PX))
                    .children(targets),
            )
    }

    pub fn render_grid(
        &self,
        ring: &FocusRing,
        id_prefix: &str,
        page_scroll: &ScrollHandle,
        on_press: CardPressHandler,
        cx: &App,
    ) -> Div {
        let targets = self.render_targets(ring, id_prefix, page_scroll, true, on_press, cx);
        div()
            .px(px(EDGE_PADDING_PX))
            .py_2()
            .flex()
            .flex_wrap()
            .gap(px(CARD_GAP_PX))
            .children(targets)
    }
}

#[derive(Default)]
pub struct BottomDetector {
    is_content_drawn: bool,
}

impl BottomDetector {
    pub fn reset(&mut self) {
        self.is_content_drawn = false;
    }

    pub fn is_reached<V: 'static>(&mut self, scroll: &ScrollHandle, cx: &mut Context<V>) -> bool {
        if !self.is_content_drawn {
            self.is_content_drawn = true;
            cx.notify();
            return false;
        }
        let does_fit = scroll.max_offset().y <= px(0.);
        does_fit || PageScroll(scroll.clone()).is_near_bottom(LOAD_MORE_DISTANCE_PX)
    }
}

fn render_card(card: &CardContent, theme: &DerivedTheme) -> impl IntoElement {
    let width = match card.shape {
        CardShape::Square => CARD_HEIGHT_PX,
        CardShape::Video => CARD_HEIGHT_PX * 16. / 9.,
        CardShape::Promo => CARD_HEIGHT_PX * 11. / 8.,
    };
    let kind = match (card.is_artist, card.is_folder) {
        (true, _) => ImageKind::Artist,
        (_, true) => ImageKind::Folder,
        _ => ImageKind::Album,
    };
    let image = TidalImage::new(card.image.clone(), kind);
    div()
        .w(px(width))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .w(px(width))
                .h(px(CARD_HEIGHT_PX))
                .rounded(px(8.))
                .overflow_hidden()
                .bg(theme.bg_surface_hover)
                .child(match card.is_artist {
                    true => image.circle(),
                    false => image.rounded(px(8.)),
                }),
        )
        .children(card.eyebrow.clone().map(|eyebrow| {
            div()
                .text_size(px(12.))
                .font_weight(TypeRole::LabelSmall.emphasized_weight())
                .text_color(theme.accent)
                .truncate()
                .child(eyebrow.to_uppercase())
        }))
        .child(
            div()
                .text_size(px(18.))
                .font_weight(TypeRole::BodyLarge.emphasized_weight())
                .truncate()
                .child(card.title.clone()),
        )
        .child(
            div()
                .text_size(px(15.))
                .text_color(theme.text_muted)
                .truncate()
                .child(card.subtitle.clone()),
        )
}

fn render_view_all(theme: &DerivedTheme) -> impl IntoElement {
    div()
        .w(px(CARD_HEIGHT_PX))
        .h(px(CARD_HEIGHT_PX))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .bg(theme.bg_surface_hover)
        .text_size(px(20.))
        .font_weight(TypeRole::BodyLarge.emphasized_weight())
        .child("View all")
}
