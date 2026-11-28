use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::button::{render_button, ButtonStyle};
use super::focus::{FocusRing, FocusTarget};
use super::TvRequest;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::pages::api;
use crate::pages::cards::{card_content, CardOptions};
use crate::pages::item::{self, ItemAction};
use crate::pages::json::JsonExt;
use crate::pages::loading::{request, LoadState, PageError};
use crate::pages::media_card::{CardContent, CardShape};
use crate::pages::{play_row_track, resolve_section_hint, CurrentUser, HomeFeedCache};
use crate::playback::Player;
use crate::video::VideoPlayer;

const SHORTCUT_SECTION: &str = "SHORTCUT_LIST";
const CARD_HEIGHT_PX: f32 = 200.;
const CARD_GAP_PX: f32 = 24.;
const EDGE_PADDING_PX: f32 = 48.;

struct Row {
    title: SharedString,
    is_title_shown: bool,
    hint: Option<String>,
    items: Vec<Value>,
    cards: Vec<CardContent>,
    scroll: ScrollHandle,
}

pub struct TvHome {
    player: Entity<Player>,
    ring: FocusRing,
    scroll: ScrollHandle,
    slug: String,
    state: LoadState<()>,
    rows: Vec<Row>,
    _task: Option<Task<()>>,
}

impl EventEmitter<TvRequest> for TvHome {}

impl TvHome {
    pub fn new(player: Entity<Player>, ring: FocusRing, cx: &mut Context<Self>) -> Self {
        let mut home = Self {
            player,
            ring,
            scroll: ScrollHandle::new(),
            slug: HomeFeedCache::current_slug(cx),
            state: LoadState::Loading,
            rows: Vec::new(),
            _task: None,
        };
        let sections = cx
            .try_global::<HomeFeedCache>()
            .and_then(|cache| cache.sections(&home.slug));
        match sections {
            Some(sections) => home.show(&sections, cx),
            None => home.load(cx),
        }
        home
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        let slug = self.slug.clone();
        self._task = Some(request(
            cx,
            move |client| api::fetch_home_page(client, slug),
            |this, result, cx| this.apply(result, cx),
        ));
        cx.notify();
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        let page = match result {
            Ok(page) => page,
            Err(error) => {
                log::warn!("[tv] home failed to load: {}", error.message);
                self.state = LoadState::Failed(error);
                cx.notify();
                return;
            }
        };
        self.show(page.list("sections"), cx);
    }

    fn show(&mut self, sections: &[Value], cx: &mut Context<Self>) {
        let options = CardOptions {
            user_id: cx.try_global::<CurrentUser>().and_then(|user| user.0),
            subtitle: None,
            is_explicit_shown: true,
        };
        self.rows = sections
            .iter()
            .filter_map(|section| {
                let items = section.list("items").to_vec();
                let section_type = section.text("sectionType");
                let hint = resolve_section_hint(section_type, &items);
                let cards: Vec<CardContent> = items
                    .iter()
                    .map(|item| card_content(item, hint.as_deref(), &options))
                    .collect();
                (!items.is_empty()).then(|| Row {
                    title: section.text("title").unwrap_or_default().to_string().into(),
                    is_title_shown: section_type != Some(SHORTCUT_SECTION),
                    hint,
                    items,
                    cards,
                    scroll: ScrollHandle::new(),
                })
            })
            .collect();
        self.state = LoadState::Ready(());
        cx.notify();
    }

    fn activate(&mut self, row: usize, index: usize, cx: &mut Context<Self>) {
        let Some((row, item)) = self
            .rows
            .get(row)
            .and_then(|row| Some((row, row.items.get(index)?)))
        else {
            return;
        };
        let hint = row.hint.as_deref();
        match item::resolve_action(item, hint) {
            ItemAction::Open(view) => cx.emit(TvRequest::Open(view)),
            ItemAction::OpenUrl(url) => cx.open_url(&url),
            ItemAction::PlayTrack => {
                play_row_track(&self.player, &row.title, &row.items, hint, item, cx);
                cx.emit(TvRequest::ShowNowPlaying);
            }
            ItemAction::PlayVideo => VideoPlayer::open_item(item, cx),
            ItemAction::None => {}
        }
    }

    fn render_row(
        &self,
        row_index: usize,
        row: &Row,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let cards = row.cards.iter().enumerate().map(|(index, card)| {
            let entity = cx.entity().downgrade();
            FocusTarget::new(
                &self.ring,
                format!("tv-home-{row_index}-{index}"),
                render_card(card, theme),
            )
            .group(format!("tv-home-row-{row_index}"))
            .scroller(&row.scroll)
            .scroller(&self.scroll)
            .with_default(row_index == 0 && index == 0)
            .on_press(move |_, cx| {
                entity
                    .update(cx, |home, cx| home.activate(row_index, index, cx))
                    .ok();
            })
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .when(row.is_title_shown && !row.title.is_empty(), |this| {
                this.child(
                    div()
                        .px(px(EDGE_PADDING_PX))
                        .text_size(px(26.))
                        .font_weight(TypeRole::TitleLarge.emphasized_weight())
                        .child(row.title.clone()),
                )
            })
            .child(
                div()
                    .id(SharedString::from(format!("tv-home-row-{row_index}")))
                    .overflow_x_scroll()
                    .track_scroll(&row.scroll)
                    .px(px(EDGE_PADDING_PX))
                    .py_2()
                    .flex()
                    .gap(px(CARD_GAP_PX))
                    .children(cards),
            )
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

impl Render for TvHome {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let body = match &self.state {
            LoadState::Loading => div().into_any_element(),
            LoadState::Failed(error) => div()
                .flex()
                .flex_col()
                .items_center()
                .gap_6()
                .pt(px(120.))
                .child(div().text_size(px(20.)).child(error.message.clone()))
                .child(
                    render_button(
                        &self.ring,
                        "tv-home-retry",
                        None,
                        Some("Retry".into()),
                        ButtonStyle::Primary,
                        &theme,
                    )
                    .with_default(true)
                    .on_press({
                        let entity = cx.entity().downgrade();
                        move |_, cx| {
                            entity.update(cx, |home, cx| home.load(cx)).ok();
                        }
                    }),
                )
                .into_any_element(),
            LoadState::Ready(()) => div()
                .flex()
                .flex_col()
                .gap(px(40.))
                .children(
                    self.rows
                        .iter()
                        .enumerate()
                        .map(|(index, row)| self.render_row(index, row, &theme, cx)),
                )
                .into_any_element(),
        };
        div()
            .id("tv-home")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .child(body)
    }
}
