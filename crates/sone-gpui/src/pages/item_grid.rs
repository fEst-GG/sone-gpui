use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::cards::{card_content, resolve_media_target, CardOptions};
use super::item::{self, ItemAction, ItemKind};
use super::loading::CurrentUser;
use super::measure::MeasuredWidth;
use super::media_card::MediaCard;
use super::page::animate_pulse;
use super::play::{self, parse_tracks, play_media};
use crate::appearance::DerivedTheme;
use crate::navigation::ViewSelected;
use crate::playback::{PlaybackSource, Player};
use crate::video::VideoPlayer;

pub const GRID_GAP: f32 = 20.;
const COLUMN_BREAKPOINTS: [(f32, usize); 5] =
    [(1280., 6), (1024., 5), (768., 4), (512., 3), (384., 2)];
pub const SKELETON_COUNT: usize = 18;

pub fn count_grid_columns(width: f32) -> usize {
    COLUMN_BREAKPOINTS
        .iter()
        .find(|(min_width, _)| width >= *min_width)
        .map_or(1, |(_, columns)| *columns)
}

pub fn measure_grid_card_width(width: f32) -> f32 {
    let columns = count_grid_columns(width) as f32;
    ((width - (columns - 1.) * GRID_GAP) / columns).max(0.)
}

#[derive(Clone, Copy)]
pub enum GridColumns {
    Container,
    Viewport { max_columns: usize },
}

fn count_viewport_columns(viewport_width: f32) -> usize {
    match viewport_width {
        w if w >= 1280. => 6,
        w if w >= 1024. => 5,
        w if w >= 768. => 4,
        w if w >= 640. => 3,
        _ => 2,
    }
}

pub struct ItemGrid {
    columns: GridColumns,
    id: SharedString,
    title: String,
    items: Vec<Value>,
    player: Entity<Player>,
    artist_id: Option<u64>,
    width: MeasuredWidth,
    is_loading_more: bool,
    has_play_buttons: bool,
    has_more_buttons: bool,
    accepts_drops: bool,
    is_play_hidden_for_uniform_lists: bool,
}

impl EventEmitter<ViewSelected> for ItemGrid {}

impl ItemGrid {
    pub fn new(
        id: impl Into<SharedString>,
        title: impl Into<String>,
        items: Vec<Value>,
        artist_id: Option<u64>,
        player: Entity<Player>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            items,
            player,
            artist_id,
            width: MeasuredWidth::default(),
            is_loading_more: false,
            has_play_buttons: true,
            has_more_buttons: false,
            accepts_drops: false,
            is_play_hidden_for_uniform_lists: false,
            columns: GridColumns::Container,
        }
    }

    pub fn with_columns(mut self, columns: GridColumns) -> Self {
        self.columns = columns;
        self
    }

    pub fn hide_play_on_uniform_lists(mut self) -> Self {
        self.is_play_hidden_for_uniform_lists = true;
        self
    }

    pub fn with_more_buttons(mut self) -> Self {
        self.has_more_buttons = true;
        self
    }

    pub fn with_drops(mut self) -> Self {
        self.accepts_drops = true;
        self
    }

    pub fn without_play_buttons(mut self) -> Self {
        self.has_play_buttons = false;
        self
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn extend(&mut self, items: Vec<Value>, cx: &mut Context<Self>) {
        self.items.extend(items);
        cx.notify();
    }

    pub fn set_loading_more(&mut self, is_loading_more: bool, cx: &mut Context<Self>) {
        self.is_loading_more = is_loading_more;
        cx.notify();
    }

    fn activate(&mut self, item: &Value, cx: &mut Context<Self>) {
        match item::resolve_action(item, None) {
            ItemAction::Open(view) => cx.emit(ViewSelected(view)),
            ItemAction::OpenUrl(url) => cx.open_url(&url),
            ItemAction::PlayTrack => {
                let tracks: Vec<Value> = self
                    .items
                    .iter()
                    .filter(|candidate| item::kind(candidate, None) == ItemKind::Track)
                    .cloned()
                    .collect();
                let source = PlaybackSource {
                    kind: "view-all".into(),
                    id: self.title.clone(),
                    name: self.title.clone(),
                };
                play::play_tracks(
                    &self.player,
                    parse_tracks(&tracks),
                    item.get("id").and_then(Value::as_u64),
                    source,
                    cx,
                );
            }
            ItemAction::PlayVideo => VideoPlayer::open_item(item, cx),
            ItemAction::None => {}
        }
    }

    fn play_item(&mut self, item: &Value, cx: &mut Context<Self>) {
        if let Some((target, name)) = resolve_media_target(item, None) {
            play_media(target, name, self.player.clone(), cx);
        }
    }
}

impl Render for ItemGrid {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let width = self.width.get().unwrap_or(1000.);
        let card_width = match self.columns {
            GridColumns::Container => measure_grid_card_width(width),
            GridColumns::Viewport { max_columns } => {
                let columns = count_viewport_columns(f32::from(window.viewport_size().width))
                    .min(max_columns);
                ((width - (columns as f32 - 1.) * GRID_GAP) / columns as f32).max(0.)
            }
        };
        let has_only_artists = !self.items.is_empty()
            && self
                .items
                .iter()
                .all(|item| item::kind(item, None) == ItemKind::Artist);
        let has_only_mixes = !self.items.is_empty()
            && self
                .items
                .iter()
                .all(|item| item::kind(item, None) == ItemKind::Mix);
        let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
        let cards: Vec<AnyElement> = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let options = CardOptions {
                    user_id,
                    subtitle: self
                        .artist_id
                        .filter(|_| item::kind(item, None) == ItemKind::Album)
                        .and_then(|artist_id| item::format_artist_album_subtitle(item, artist_id)),
                    is_explicit_shown: self.artist_id.is_some(),
                };
                let mut content = card_content(item, None, &options);
                content.is_artist = content.is_artist || has_only_artists;
                content.has_play_button = content.has_play_button
                    && self.has_play_buttons
                    && !has_only_artists
                    && !has_only_mixes;
                if content.is_loved_tracks {
                    content.subtitle = "Collection".into();
                }
                let menu = super::menu_target::build_menu_target(item, None, cx);
                let activate_item = item.clone();
                let play_target = item.clone();
                let can_play =
                    content.has_play_button && resolve_media_target(item, None).is_some();
                let mut card = MediaCard::new(
                    ElementId::NamedInteger(self.id.clone(), index as u64),
                    content,
                )
                .width(card_width)
                .selector(format!("{}-{index}", self.id))
                .on_click(cx.listener(move |this, _, _, cx| this.activate(&activate_item, cx)));
                if let Some(target) = menu {
                    card = card.menu(target);
                }
                if self.has_more_buttons {
                    card = card.more_button();
                }
                if self.accepts_drops {
                    card = card.with_drops();
                }
                if can_play {
                    card = card.on_play(
                        cx.listener(move |this, _, _, cx| this.play_item(&play_target, cx)),
                    );
                }
                card.into_any_element()
            })
            .collect();
        div().relative().w_full().child(self.width.probe()).child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(GRID_GAP))
                .children(cards)
                .when(self.is_loading_more, |this| {
                    this.children((0..6).map(|_| render_card_skeleton(card_width, &theme)))
                }),
        )
    }
}

pub fn render_card_skeleton(width: f32, theme: &DerivedTheme) -> AnyElement {
    div()
        .w(px(width))
        .p_3()
        .child(animate_pulse(
            div()
                .w_full()
                .h(px((width - 24.).max(0.)))
                .rounded_md()
                .mb_2()
                .bg(theme.bg_surface_hover),
        ))
        .child(animate_pulse(
            div()
                .w(relative(0.75))
                .h(px(16.))
                .rounded(px(4.))
                .mb_1()
                .bg(theme.bg_surface_hover),
        ))
        .child(animate_pulse(
            div()
                .w(relative(0.5))
                .h(px(12.))
                .rounded(px(4.))
                .bg(theme.bg_surface_hover),
        ))
        .into_any_element()
}

pub fn render_grid_skeleton(width: f32, count: usize, theme: &DerivedTheme) -> Div {
    let card_width = measure_grid_card_width(width);
    div()
        .flex()
        .flex_wrap()
        .gap(px(GRID_GAP))
        .children((0..count).map(|index| {
            div()
                .debug_selector(move || format!("skeleton-card-{index}"))
                .child(render_card_skeleton(card_width, theme))
        }))
}

#[cfg(test)]
mod tests {
    use super::{count_grid_columns, measure_grid_card_width};

    #[test]
    fn the_grid_adds_columns_at_the_container_breakpoints() {
        assert_eq!(count_grid_columns(300.), 1);
        assert_eq!(count_grid_columns(384.), 2);
        assert_eq!(count_grid_columns(600.), 3);
        assert_eq!(count_grid_columns(900.), 4);
        assert_eq!(count_grid_columns(1100.), 5);
        assert_eq!(count_grid_columns(1400.), 6);
        assert_eq!(measure_grid_card_width(1100.), (1100. - 4. * 20.) / 5.);
    }
}
