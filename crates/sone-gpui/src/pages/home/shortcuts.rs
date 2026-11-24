use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::Home;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::library::track_list::render_ai_badge;
use crate::navigation::{AppView, ViewSelected};
use crate::pages::item::{self, ItemAction};
use crate::pages::json::JsonExt;

const SHORTCUT_LIMIT: usize = 7;
const TILE_HEIGHT: f32 = 56.;
const GRID_COLUMNS: usize = 3;

fn render_tile(
    id: ElementId,
    image: AnyElement,
    title: String,
    is_ai: bool,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let hover_bg = theme.bg_inset;
    let group = SharedString::from(format!("{id:?}"));
    div()
        .id(id)
        .group(group.clone())
        .flex()
        .items_center()
        .h(px(TILE_HEIGHT))
        .rounded(px(4.))
        .overflow_hidden()
        .cursor_pointer()
        .bg(theme.bg_inset.alpha(0.4))
        .shadow_sm()
        .hover(move |style| style.bg(hover_bg).shadow_md())
        .child(
            div()
                .relative()
                .size(px(TILE_HEIGHT))
                .flex_shrink_0()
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
                        .line_height(px(20.))
                        .font_weight(TypeRole::TitleSmall.emphasized_weight())
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(title),
                )
                .when(is_ai, |this| this.child(render_ai_badge(theme))),
        )
}

pub fn render_shortcuts(items: &[Value], theme: &DerivedTheme, cx: &mut Context<Home>) -> Div {
    let loved = render_tile(
        "shortcut-loved".into(),
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(linear_gradient(
                135.,
                linear_color_stop(rgb(0x450af5), 0.),
                linear_color_stop(rgb(0x00d2ff), 1.),
            ))
            .child(
                svg()
                    .path("icons/heart-filled.svg")
                    .size(px(22.))
                    .text_color(rgb(0xffffff)),
            )
            .into_any_element(),
        "Loved Tracks".to_string(),
        false,
        theme,
    )
    .on_click(cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Favorites))));
    let mut tiles = vec![loved.into_any_element()];
    for (index, shortcut) in items.iter().take(SHORTCUT_LIMIT).enumerate() {
        let target = shortcut.clone();
        tiles.push(
            render_tile(
                ElementId::NamedInteger("shortcut".into(), index as u64),
                TidalImage::new(item::image(shortcut, 160), ImageKind::Album).into_any_element(),
                item::title(shortcut),
                shortcut.flag("ai") == Some(true),
                theme,
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                if let ItemAction::Open(view) = item::action(&target, Some("SHORTCUT_LIST")) {
                    cx.emit(ViewSelected(view));
                }
            }))
            .into_any_element(),
        );
    }
    let rows: Vec<AnyElement> = tiles
        .chunks_mut(GRID_COLUMNS)
        .map(|chunk| {
            div()
                .flex()
                .gap_3()
                .children(chunk.iter_mut().map(|tile| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(std::mem::replace(tile, div().into_any_element()))
                        .into_any_element()
                }))
                .into_any_element()
        })
        .collect();
    div().mb_10().flex().flex_col().gap_3().children(rows)
}
