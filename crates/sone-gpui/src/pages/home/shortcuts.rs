use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::Home;
use crate::appearance::{render_loved_icon, DerivedTheme, TypeRole};
use crate::artwork::{left_corners, ImageKind, TidalImage};
use crate::library::play_loved_tracks;
use crate::library::track_list::render_ai_badge;
use crate::navigation::{AppView, ViewSelected};
use crate::pages::cards::resolve_media_target;
use crate::pages::item::{self, ItemAction, ItemKind};
use crate::pages::json::JsonExt;
use crate::pages::play::{parse_tracks, play_media, play_tracks};
use crate::playback::{PlaybackSource, Player};

const SHORTCUT_LIMIT: usize = 7;
const TILE_HEIGHT: f32 = 56.;
const GRID_COLUMNS: usize = 3;

fn render_tile(
    id: ElementId,
    image: AnyElement,
    title: String,
    is_ai: bool,
    cover_selector: String,
    on_play: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let hover_bg = theme.bg_inset;
    let group = SharedString::from(format!("{id:?}"));
    div()
        .id(id)
        .group(group.clone())
        .flex()
        .items_center()
        .min_w_0()
        .h(px(TILE_HEIGHT))
        .rounded(px(4.))
        .overflow_hidden()
        .cursor_pointer()
        .bg(theme.bg_inset.alpha(0.4))
        .shadow_sm()
        .hover(move |style| style.bg(hover_bg).shadow_md())
        .child(
            div()
                .id(SharedString::from(cover_selector.clone()))
                .debug_selector(move || cover_selector)
                .relative()
                .size(px(TILE_HEIGHT))
                .flex_shrink_0()
                .on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    on_play(event, window, cx);
                })
                .child(image)
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgba(0x00000066))
                        .invisible()
                        .group_hover(group, |style| style.visible())
                        .child(
                            svg()
                                .path("icons/play-filled.svg")
                                .size(px(18.))
                                .text_color(rgb(0xffffff)),
                        ),
                ),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .gap(px(6.))
                .px_3()
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(13.))
                        .font_weight(TypeRole::TitleSmall.emphasized_weight())
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(title),
                )
                .when(is_ai, |this| this.child(render_ai_badge(theme))),
        )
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
        move |_, _, cx| play_loved_tracks(loved_player.clone(), cx),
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
        tiles.push(
            render_tile(
                ElementId::NamedInteger("shortcut".into(), index as u64),
                TidalImage::new(item::image(shortcut, 160), ImageKind::Album)
                    .rounded_left(px(4.))
                    .into_any_element(),
                item::title(shortcut),
                shortcut.flag("ai") == Some(true),
                format!("shortcut-cover-{index}"),
                move |_, _, cx| play_shortcut(&cover_target, &queue_items, &item_player, cx),
                theme,
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                if let ItemAction::Open(view) = item::resolve_action(&target, Some("SHORTCUT_LIST"))
                {
                    cx.emit(ViewSelected(view));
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
