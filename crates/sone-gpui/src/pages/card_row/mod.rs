use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::cards::{
    card_content, measure_card_width, resolve_card_shape, resolve_media_target, CardOptions,
    CARD_GAP,
};
use super::horizontal_scroll::HorizontalScroll;
use super::item::{self, ItemAction, ItemKind};
use super::loading::CurrentUser;
use super::measure::MeasuredWidth;
use super::media_card::MediaCard;
use super::menu_target::build_menu_target;
use super::play::{self, parse_tracks, play_media};
use crate::appearance::DerivedTheme;
use crate::navigation::{AppView, ViewSelected};
use crate::playback::{PlaybackSource, Player};

mod header;

pub struct RowSpec {
    pub title: String,
    pub header: Option<Value>,
    pub section_type: Option<String>,
    pub items: Vec<Value>,
    pub view_all: Option<AppView>,
    pub artist_id: Option<u64>,
    pub is_inset: bool,
    pub has_play_buttons: bool,
}

pub struct CardRow {
    id: SharedString,
    spec: RowSpec,
    section_type_hint: Option<String>,
    player: Entity<Player>,
    scroll: HorizontalScroll,
    width: MeasuredWidth,
}

impl EventEmitter<ViewSelected> for CardRow {}

impl CardRow {
    pub fn new(id: impl Into<SharedString>, spec: RowSpec, player: Entity<Player>) -> Self {
        let is_mixed = spec
            .items
            .iter()
            .map(item::item_type)
            .filter(|kind| !kind.is_empty())
            .collect::<std::collections::HashSet<_>>()
            .len()
            > 1;
        let section_type_hint = spec.section_type.clone().filter(|_| !is_mixed);
        Self {
            id: id.into(),
            spec,
            section_type_hint,
            player,
            scroll: HorizontalScroll::new(),
            width: MeasuredWidth::default(),
        }
    }

    #[cfg(test)]
    pub fn can_scroll_left(&self) -> bool {
        self.scroll.can_scroll_left()
    }

    #[cfg(test)]
    pub fn can_scroll_right(&self) -> bool {
        self.scroll.can_scroll_right()
    }

    pub fn scroll_by_page(&mut self, direction: f32, cx: &mut Context<Self>) {
        self.scroll.scroll_by(direction, 1., CARD_GAP, cx);
    }

    fn activate(&mut self, item: &Value, cx: &mut Context<Self>) {
        let hint = self.section_type_hint.as_deref();
        match item::resolve_action(item, hint) {
            ItemAction::Open(view) => cx.emit(ViewSelected(view)),
            ItemAction::OpenUrl(url) => cx.open_url(&url),
            ItemAction::PlayTrack => self.play_track(item, cx),
            ItemAction::PlayVideo | ItemAction::None => {}
        }
    }

    fn play_track(&mut self, item: &Value, cx: &mut Context<Self>) {
        let hint = self.section_type_hint.as_deref();
        let track_items: Vec<Value> = self
            .spec
            .items
            .iter()
            .filter(|candidate| item::kind(candidate, hint) == ItemKind::Track)
            .cloned()
            .collect();
        let start_id = item.get("id").and_then(Value::as_u64);
        let source = PlaybackSource {
            kind: "home-section".into(),
            id: self.spec.title.clone(),
            name: self.spec.title.clone(),
        };
        play::play_tracks(
            &self.player,
            parse_tracks(&track_items),
            start_id,
            source,
            cx,
        );
    }

    fn play_item(&mut self, item: &Value, cx: &mut Context<Self>) {
        let hint = self.section_type_hint.as_deref();
        if item::kind(item, hint) == ItemKind::Track {
            self.play_track(item, cx);
            return;
        }
        if let Some((target, name)) = resolve_media_target(item, hint) {
            play_media(target, name, self.player.clone(), cx);
        }
    }

    fn render_cards(&self, container_width: f32, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let hint = self.section_type_hint.as_deref();
        let options = CardOptions {
            user_id: cx.try_global::<CurrentUser>().and_then(|user| user.0),
            subtitle: None,
            is_explicit_shown: true,
        };
        self.spec
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let shape = resolve_card_shape(item, hint);
                let mut content = card_content(item, hint, &options);
                content.has_play_button = content.has_play_button && self.spec.has_play_buttons;
                if let Some(artist_id) = self.spec.artist_id.filter(|_| hint == Some("ALBUM_LIST"))
                {
                    if let Some(subtitle) = item::format_artist_album_subtitle(item, artist_id) {
                        content.subtitle = subtitle.into();
                    }
                }
                let menu = build_menu_target(item, hint, cx);
                let item = item.clone();
                let play_item = item.clone();
                let mut card = MediaCard::new(
                    ElementId::NamedInteger(self.id.clone(), index as u64),
                    content,
                )
                .width(measure_card_width(shape, container_width))
                .selector(format!("{}-{index}", self.id))
                .on_click(cx.listener(move |this, _, _, cx| this.activate(&item, cx)));
                if let Some(target) = menu {
                    card = card.menu(target);
                }
                if self.spec.has_play_buttons
                    && (resolve_media_target(&play_item, hint).is_some()
                        || item::kind(&play_item, hint) == ItemKind::Track)
                {
                    card = card
                        .on_play(cx.listener(move |this, _, _, cx| this.play_item(&play_item, cx)));
                }
                card.into_any_element()
            })
            .collect()
    }
}

impl Render for CardRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        if self.spec.items.is_empty() {
            return div().into_any_element();
        }
        let container_width = self.width.get().unwrap_or(1000.);
        let can_left = self.scroll.can_scroll_left();
        let can_right = self.scroll.can_scroll_right();
        let cards = self.render_cards(container_width, cx);
        let probe = self.width.probe();
        div()
            .map(|this| {
                if self.spec.is_inset {
                    this.px_8().pb_8()
                } else {
                    this.mb_8()
                }
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .mb_4()
                    .child(self.render_title(&theme, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .gap_2()
                            .child(self.render_arrow(
                                "row-left",
                                "icons/chevron-left.svg",
                                can_left,
                                -1.,
                                &theme,
                                cx,
                            ))
                            .child(self.render_arrow(
                                "row-right",
                                "icons/chevron-right.svg",
                                can_right,
                                1.,
                                &theme,
                                cx,
                            ))
                            .children(self.render_view_all(&theme, cx)),
                    ),
            )
            .child(
                div().relative().w_full().child(probe).child(
                    div()
                        .id("row-track")
                        .flex()
                        .gap(px(CARD_GAP))
                        .pb_2()
                        .overflow_x_scroll()
                        .restrict_scroll_to_axis()
                        .track_scroll(self.scroll.handle())
                        .children(cards),
                ),
            )
            .into_any_element()
    }
}
