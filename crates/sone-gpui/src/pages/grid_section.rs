use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::cards::resolve_media_target;
use super::item::{self, ItemAction, ItemKind};
use super::json::JsonExt;
use super::links::{parse_artist_refs, render_artist_links};
use super::measure::MeasuredWidth;
use super::play::{self, parse_tracks, play_media};
use crate::appearance::{render_loved_icon, render_tracked_line, DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::library::track_list::{render_ai_badge, render_explicit_badge};
use crate::navigation::{AppView, ViewSelected};
use crate::playback::{ContentPrefs, PlaybackSource, Player, BLOCKED_OPACITY};

const MIN_COLUMN_WIDTH: f32 = 288.;
const COLUMN_GAP: f32 = 24.;
const MAX_COLUMNS: usize = 3;
const GRID_ROWS: usize = 3;
const IDLE_ROW_DELAY: Duration = Duration::from_millis(0);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GridKind {
    Tracks,
    Compact,
}

pub struct GridSpec {
    pub title: String,
    pub section_type: Option<String>,
    pub items: Vec<Value>,
    pub view_all: Option<AppView>,
    pub kind: GridKind,
}

pub fn compute_column_count(width: f32) -> usize {
    if width <= 0. {
        return 1;
    }
    let fits = ((width + COLUMN_GAP) / (MIN_COLUMN_WIDTH + COLUMN_GAP)).floor() as usize;
    fits.clamp(1, MAX_COLUMNS)
}

pub struct GridSection {
    id: SharedString,
    spec: GridSpec,
    player: Entity<Player>,
    width: MeasuredWidth,
}

impl EventEmitter<ViewSelected> for GridSection {}

impl GridSection {
    pub fn new(id: impl Into<SharedString>, spec: GridSpec, player: Entity<Player>) -> Self {
        Self {
            id: id.into(),
            spec,
            player,
            width: MeasuredWidth::default(),
        }
    }

    fn hint(&self) -> Option<&str> {
        self.spec.section_type.as_deref()
    }

    fn play_track(&mut self, item: &Value, cx: &mut Context<Self>) {
        let hint = self.hint();
        let playable: Vec<Value> = self
            .spec
            .items
            .iter()
            .filter(|candidate| {
                item::kind(candidate, hint) == ItemKind::Track && !item::is_my_tracks(candidate)
            })
            .cloned()
            .collect();
        let source = PlaybackSource {
            kind: "home-section".into(),
            id: self.spec.title.clone(),
            name: self.spec.title.clone(),
        };
        let start_id = item.count("id");
        play::play_tracks(&self.player, parse_tracks(&playable), start_id, source, cx);
    }

    fn activate(&mut self, item: &Value, cx: &mut Context<Self>) {
        if item::is_my_tracks(item) {
            cx.emit(ViewSelected(AppView::Favorites));
            return;
        }
        let is_track = item::kind(item, self.hint()) == ItemKind::Track;
        if is_track && self.spec.kind == GridKind::Tracks {
            self.play_track(item, cx);
            return;
        }
        if is_track {
            if let Some(view) = item.get("album").and_then(item::build_album_view) {
                cx.emit(ViewSelected(view));
            }
            return;
        }
        if let ItemAction::Open(view) = item::resolve_action(item, self.hint()) {
            cx.emit(ViewSelected(view));
        }
    }

    fn play_item(&mut self, item: &Value, cx: &mut Context<Self>) {
        if item::kind(item, self.hint()) == ItemKind::Track {
            self.play_track(item, cx);
        } else if let Some((target, name)) = resolve_media_target(item, self.hint()) {
            play_media(target, name, self.player.clone(), cx);
        }
    }

    fn render_item(
        &self,
        index: usize,
        item: &Value,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hint = self.hint();
        let is_my_tracks = item::is_my_tracks(item);
        let is_track = item::kind(item, hint) == ItemKind::Track;
        let prefs = ContentPrefs::current(cx);
        let is_flagged = prefs
            .block_reason_for_flags(item.flag("explicit"), item.flag("ai"))
            .is_some();
        let is_blocked = !is_my_tracks
            && match (self.spec.kind, is_track) {
                (GridKind::Compact, false) => !prefs.allow_ai && item.flag("ai") == Some(true),
                _ => is_flagged,
            };
        let is_inert = is_blocked && self.spec.kind == GridKind::Tracks;
        let can_play = !is_my_tracks
            && !is_blocked
            && (is_track || resolve_media_target(item, hint).is_some());
        let group = SharedString::from(format!("{}-item-{index}", self.id));
        let hover_bg = theme.bg_inset;
        let title = if is_my_tracks {
            "Loved Tracks".to_string()
        } else {
            item::title(item)
        };
        let activate_item = item.clone();
        let play_target = item.clone();
        let secondary: AnyElement = if is_my_tracks {
            div().child("Collection").into_any_element()
        } else if is_track && !parse_artist_refs(item).is_empty() {
            render_artist_links(
                ElementId::NamedInteger(group.clone(), 0),
                &parse_artist_refs(item),
                "",
                theme,
                cx,
            )
            .into_any_element()
        } else {
            div().child(item::subtitle(item, None)).into_any_element()
        };
        let selector = group.to_string();
        div()
            .id(ElementId::NamedInteger(self.id.clone(), index as u64))
            .debug_selector(move || selector)
            .group(group.clone())
            .flex()
            .items_center()
            .gap_3()
            .p_2()
            .rounded_md()
            .when(is_blocked, |this| this.opacity(BLOCKED_OPACITY))
            .map(|this| match is_inert {
                true => this.cursor_default(),
                false => this.cursor_pointer().hover(move |style| style.bg(hover_bg)),
            })
            .child(
                div()
                    .relative()
                    .size(px(40.))
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(theme.bg_surface_hover)
                    .child(if is_my_tracks {
                        render_loved_icon(16., Corners::all(px(4.))).into_any_element()
                    } else {
                        TidalImage::new(item::image(item, 160), ImageKind::Album)
                            .rounded(px(4.))
                            .into_any_element()
                    })
                    .when(can_play, |this| {
                        this.child(
                            div()
                                .id("play-overlay")
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(rgba(0x00000066))
                                .invisible()
                                .group_hover(group.clone(), |style| style.visible())
                                .child(
                                    svg()
                                        .path("icons/play-filled.svg")
                                        .size(px(14.))
                                        .text_color(rgb(0xffffff)),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.play_item(&play_target, cx);
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .text_size(px(14.))
                                    .line_height(px(21.))
                                    .font_weight(TypeRole::TitleSmall.weight())
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(title),
                            )
                            .when(
                                !is_my_tracks
                                    && (is_track || self.spec.kind == GridKind::Tracks)
                                    && item.flag("explicit") == Some(true),
                                |this| this.child(render_explicit_badge(theme)),
                            )
                            .when(!is_my_tracks && item.flag("ai") == Some(true), |this| {
                                this.child(render_ai_badge(theme))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .font_weight(TypeRole::BodySmall.weight())
                            .text_color(theme.text_muted)
                            .truncate()
                            .child(secondary),
                    ),
            )
            .when(!is_inert, |this| {
                this.on_click(cx.listener(move |this, _, _, cx| this.activate(&activate_item, cx)))
            })
            .into_any_element()
    }
}

impl Render for GridSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let _ = IDLE_ROW_DELAY;
        let width = self.width.get().unwrap_or(0.);
        let needed_columns = self.spec.items.len().div_ceil(GRID_ROWS).max(1);
        let columns = compute_column_count(width).min(needed_columns);
        let visible = self
            .spec
            .items
            .iter()
            .take(columns * GRID_ROWS)
            .cloned()
            .collect::<Vec<_>>();
        let view_all = self.spec.view_all.clone();
        let hover_text = theme.text_primary;
        let mut grid = Vec::new();
        for column in 0..columns {
            let rows: Vec<AnyElement> = visible
                .iter()
                .enumerate()
                .skip(column * GRID_ROWS)
                .take(GRID_ROWS)
                .map(|(index, item)| self.render_item(index, item, &theme, cx))
                .collect();
            grid.push(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(rows)
                    .into_any_element(),
            );
        }
        div()
            .mb_8()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb_4()
                    .child(
                        div()
                            .text_size(px(22.))
                            .line_height(px(33.))
                            .font_weight(TypeRole::TitleLarge.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child(self.spec.title.clone()),
                    )
                    .when_some(view_all, |this, view| {
                        this.child(
                            div()
                                .id("grid-view-all")
                                .text_size(px(13.))
                                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                                .text_color(theme.text_muted)
                                .cursor_pointer()
                                .hover(move |style| style.text_color(hover_text))
                                .child(render_tracked_line("VIEW ALL", 13., 0.05))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(ViewSelected(view.clone()))
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(self.width.probe())
                    .child(div().flex().gap(px(COLUMN_GAP)).children(grid)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::compute_column_count;

    #[test]
    fn the_grid_drops_columns_as_the_width_shrinks() {
        assert_eq!(compute_column_count(0.), 1);
        assert_eq!(compute_column_count(300.), 1);
        assert_eq!(compute_column_count(600.), 2);
        assert_eq!(compute_column_count(1000.), 3);
        assert_eq!(compute_column_count(3000.), 3);
    }
}
