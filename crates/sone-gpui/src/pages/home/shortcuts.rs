use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::Home;
use crate::appearance::{render_loved_icon, DerivedTheme};
use crate::artwork::{left_corners, ImageKind, TidalImage};
use crate::library::play_loved_tracks;
use crate::library::track_list::render_ai_badge;
use crate::media_row::{MediaRow, RowStyle};
use crate::navigation::{AppView, ViewSelected};
use crate::pages::cards::resolve_media_target;
use crate::pages::item::{self, ItemAction, ItemKind};
use crate::pages::json::JsonExt;
use crate::pages::play::{parse_tracks, play_media, play_tracks};
use crate::playback::{PlaybackSource, Player};

const SHORTCUT_LIMIT: usize = 7;
const GRID_COLUMNS: usize = 3;

type PlayHandler = Box<dyn Fn(&mut Window, &mut App)>;

fn render_tile(
    id: ElementId,
    image: AnyElement,
    title: String,
    is_ai: bool,
    cover_selector: String,
    on_play: Option<PlayHandler>,
    theme: &DerivedTheme,
) -> MediaRow {
    MediaRow::new(id, RowStyle::Tile, image, title)
        .cover_selector(cover_selector)
        .when_some(on_play, |this, on_play| this.on_play(on_play))
        .when(is_ai, |this| this.badge(render_ai_badge(theme)))
}

fn play_shortcut(item: &Value, items: &[Value], player: &Entity<Player>, cx: &mut App) {
    let hint = Some("SHORTCUT_LIST");
    if item::kind(item, hint) == ItemKind::Track {
        let tracks: Vec<Value> = items
            .iter()
            .filter(|candidate| item::kind(candidate, hint) == ItemKind::Track)
            .cloned()
            .collect();
        let source = PlaybackSource {
            kind: "home-section".into(),
            id: "Shortcuts".into(),
            name: "Shortcuts".into(),
        };
        play_tracks(player, parse_tracks(&tracks), item.count("id"), source, cx);
    } else if let Some((target, name)) = resolve_media_target(item, hint) {
        play_media(target, name, player.clone(), cx);
    }
}

pub fn render_shortcuts(
    items: &[Value],
    player: &Entity<Player>,
    theme: &DerivedTheme,
    cx: &mut Context<Home>,
) -> Div {
    let loved_player = player.clone();
    let loved_tile = render_tile(
        "shortcut-loved".into(),
        render_loved_icon(22., left_corners(px(4.))).into_any_element(),
        "Loved Tracks".to_string(),
        false,
        "shortcut-cover-loved".to_string(),
        Some(Box::new(move |_, cx| {
            play_loved_tracks(loved_player.clone(), cx)
        })),
        theme,
    )
    .on_click(cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Favorites))));
    let mut tiles = vec![loved_tile.into_any_element()];
    let shortcut_items: Vec<Value> = items.iter().take(SHORTCUT_LIMIT).cloned().collect();
    for (index, shortcut) in shortcut_items.iter().enumerate() {
        let target = shortcut.clone();
        let cover_target = shortcut.clone();
        let queue_items = shortcut_items.clone();
        let item_player = player.clone();
        let is_link = matches!(
            item::resolve_action(shortcut, Some("SHORTCUT_LIST")),
            ItemAction::OpenUrl(_)
        );
        let on_play: Option<PlayHandler> = (!is_link).then(|| {
            Box::new(move |_: &mut Window, cx: &mut App| {
                play_shortcut(&cover_target, &queue_items, &item_player, cx)
            }) as PlayHandler
        });
        tiles.push(
            render_tile(
                ElementId::NamedInteger("shortcut".into(), index as u64),
                TidalImage::new(item::image(shortcut, 160), ImageKind::Album)
                    .rounded_left(px(4.))
                    .into_any_element(),
                item::title(shortcut),
                shortcut.flag("ai") == Some(true),
                format!("shortcut-cover-{index}"),
                on_play,
                theme,
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                match item::resolve_action(&target, Some("SHORTCUT_LIST")) {
                    ItemAction::Open(view) => cx.emit(ViewSelected(view)),
                    ItemAction::OpenUrl(url) => cx.open_url(&url),
                    _ => {}
                }
            }))
            .into_any_element(),
        );
    }
    div()
        .mb_10()
        .grid()
        .grid_cols(GRID_COLUMNS as u16)
        .gap_3()
        .children(tiles)
}
