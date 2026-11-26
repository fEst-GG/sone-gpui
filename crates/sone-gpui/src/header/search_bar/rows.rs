use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{Row, SearchBar};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::header::suggestions::DirectHit;
use crate::library::track_list::{
    format_artist_names, format_display_title, render_ai_badge, render_explicit_badge,
};
use crate::media_row::{MediaRow, RowStyle};
use crate::menu::{open_on_right_click, render_hover_more_button};
use crate::pages::item::resolve_artist_image;
use crate::pages::menu_target::build_hit_menu_target;
use crate::playback::ContentPrefs;

const TEXT_ROW_HEIGHT: f32 = 39.5;
const HISTORY_ROW_HEIGHT: f32 = 43.5;

fn resolve_row_height(index: usize, height: f32) -> f32 {
    ((index + 1) as f32 * height).round() - (index as f32 * height).round()
}

fn render_row_frame(index: usize, is_highlighted: bool, theme: &DerivedTheme) -> Stateful<Div> {
    let hover_bg = theme.border_subtle;
    div()
        .id(("search-row", index))
        .debug_selector(|| format!("search-row-{index}"))
        .group(SharedString::from(format!("search-row-{index}")))
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .py_3()
        .cursor_pointer()
        .when(is_highlighted, |this| this.bg(hover_bg))
        .hover(move |style| style.bg(hover_bg))
}

fn render_title(text: String, size: f32, theme: &DerivedTheme) -> Div {
    div()
        .min_w_0()
        .text_size(px(size))
        .line_height(px(size * 1.5))
        .font_weight(TypeRole::BodyMedium.weight())
        .text_color(theme.text_primary)
        .truncate()
        .child(text)
}

impl SearchBar {
    pub(super) fn render_row(
        &self,
        index: usize,
        row: &Row,
        is_highlighted: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Row::Hit(hit_index) = row {
            return match self.suggestions.hits.get(*hit_index) {
                Some(hit) => self.render_hit(index, *hit_index, hit, is_highlighted, theme, cx),
                None => div().into_any_element(),
            };
        }
        let activate = row.clone();
        let frame = render_row_frame(index, is_highlighted, theme)
            .on_click(cx.listener(move |this, _, _, cx| this.activate(activate.clone(), cx)));
        match row {
            Row::History(query) => {
                let removed_query = query.clone();
                frame
                    .h(px(resolve_row_height(index, HISTORY_ROW_HEIGHT)))
                    .child(
                        svg()
                            .path("icons/clock.svg")
                            .size(px(15.))
                            .flex_shrink_0()
                            .text_color(theme.text_faint),
                    )
                    .child(render_title(query.clone(), 13., theme).flex_1())
                    .child(
                        div()
                            .id(("search-forget", index))
                            .p(px(2.))
                            .flex_shrink_0()
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(14.))
                                    .text_color(theme.text_faint),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.forget(&removed_query, cx);
                            })),
                    )
                    .into_any_element()
            }
            Row::Text(suggestion) => {
                let removed_query = suggestion.query.clone();
                frame
                    .h(px(resolve_row_height(index, TEXT_ROW_HEIGHT)))
                    .child(
                        svg()
                            .path(if suggestion.is_history {
                                "icons/clock.svg"
                            } else {
                                "icons/search.svg"
                            })
                            .size(px(15.))
                            .flex_shrink_0()
                            .text_color(theme.text_faint),
                    )
                    .child(render_title(suggestion.query.clone(), 13., theme))
                    .when(suggestion.is_history, |this| {
                        this.child(
                            div()
                                .id(("search-forget", index))
                                .ml_auto()
                                .p(px(2.))
                                .flex_shrink_0()
                                .child(
                                    svg()
                                        .path("icons/x.svg")
                                        .size(px(14.))
                                        .text_color(theme.text_faint),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.forget(&removed_query, cx);
                                })),
                        )
                    })
                    .into_any_element()
            }
            Row::ViewAll => div()
                .id("search-view-all")
                .w_full()
                .py(px(10.))
                .border_t_1()
                .border_color(theme.border_subtle)
                .text_center()
                .text_size(px(12.))
                .font_weight(TypeRole::LabelMedium.emphasized_weight())
                .text_color(theme.accent)
                .cursor_pointer()
                .when(is_highlighted, |this| this.bg(theme.hl_faint))
                .hover({
                    let hover_bg = theme.hl_faint;
                    move |style| style.bg(hover_bg)
                })
                .child("View all results")
                .on_click(cx.listener(|this, _, _, cx| this.activate(Row::ViewAll, cx)))
                .into_any_element(),
            Row::Hit(_) => div().into_any_element(),
        }
    }

    fn render_hit(
        &self,
        index: usize,
        hit_index: usize,
        hit: &DirectHit,
        is_highlighted: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group = SharedString::from(format!("search-row-{index}"));
        let target = build_hit_menu_target(hit, cx);
        let more_button = render_hover_more_button(
            ElementId::NamedInteger("search-more".into(), hit_index as u64),
            group.clone(),
            target.clone(),
            theme,
        );
        let image = |image, kind| TidalImage::new(image, kind).rounded(px(4.));
        let mut badges = Vec::new();
        let (cover, title, subtitle) = match hit {
            DirectHit::Artist { name, picture, .. } => (
                TidalImage::new(resolve_artist_image(picture, 160), ImageKind::Artist)
                    .circle()
                    .into_any_element(),
                name.clone(),
                "Artist".to_string(),
            ),
            DirectHit::Album {
                title,
                cover,
                artist_name,
                is_ai,
                ..
            } => {
                if *is_ai {
                    badges.push(render_ai_badge(theme).into_any_element());
                }
                (
                    image(
                        cover.as_deref().and_then(|id| to_tidal_image_url(id, 80)),
                        ImageKind::Album,
                    )
                    .into_any_element(),
                    title.clone(),
                    format!(
                        "Album \u{b7} {}",
                        artist_name.as_deref().unwrap_or("Unknown")
                    ),
                )
            }
            DirectHit::Track { track, .. } => {
                if track.explicit == Some(true) {
                    badges.push(render_explicit_badge(theme).into_any_element());
                }
                if track.ai == Some(true) {
                    badges.push(render_ai_badge(theme).into_any_element());
                }
                let cover = track
                    .album
                    .as_ref()
                    .and_then(|album| album.cover.as_deref())
                    .and_then(|id| to_tidal_image_url(id, 80));
                (
                    image(cover, ImageKind::Album).into_any_element(),
                    format_display_title(track),
                    format!("Track \u{b7} {}", format_artist_names(track)),
                )
            }
            DirectHit::Playlist {
                title,
                image: cover,
                number_of_tracks,
                ..
            } => (
                image(
                    cover.as_deref().and_then(|id| to_tidal_image_url(id, 80)),
                    ImageKind::Playlist,
                )
                .into_any_element(),
                title.clone(),
                match number_of_tracks.filter(|count| *count > 0) {
                    Some(count) => format!("Playlist \u{b7} {count} tracks"),
                    None => "Playlist".to_string(),
                },
            ),
        };
        let (is_blocked, is_inert) = match hit {
            DirectHit::Track {
                track, album_id, ..
            } => (ContentPrefs::current(cx).blocks(track), album_id.is_none()),
            _ => (false, false),
        };
        let view = cx.entity();
        let activate = Row::Hit(hit_index);
        let row = MediaRow::new(("search-row", index), RowStyle::SearchHit, cover, title)
            .hover_group(group)
            .selector(format!("search-row-{index}"))
            .cover_selector(format!("search-cover-{index}"))
            .subtitle(subtitle)
            .with_round_cover(matches!(hit, DirectHit::Artist { .. }))
            .with_active(is_highlighted)
            .with_blocked(is_blocked)
            .with_inert(is_inert)
            .when(matches!(hit, DirectHit::Track { .. }), |this| {
                this.on_play(move |_, cx| {
                    view.update(cx, |this, cx| this.play_hit(hit_index, cx));
                })
            })
            .on_click(cx.listener(move |this, _, _, cx| this.activate(activate.clone(), cx)))
            .on_mouse_down(MouseButton::Right, open_on_right_click(target));
        badges
            .into_iter()
            .fold(row, |row, badge| row.badge(badge))
            .child(more_button)
            .into_any_element()
    }
}
