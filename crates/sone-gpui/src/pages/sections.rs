use std::collections::HashSet;

use gpui_kit::*;
use serde_json::Value;

use super::card_row::{CardRow, RowSpec};
use super::grid_section::{GridKind, GridSection, GridSpec};
use super::item;
use super::json::JsonExt;
use crate::navigation::{AppView, ViewSelected};
use crate::playback::Player;

pub enum SectionView {
    Row(Entity<CardRow>),
    Grid(Entity<GridSection>),
}

impl SectionView {
    pub fn element(&self) -> AnyElement {
        match self {
            SectionView::Row(row) => row.clone().into_any_element(),
            SectionView::Grid(grid) => grid.clone().into_any_element(),
        }
    }
}

pub fn build_sections<V: EventEmitter<ViewSelected> + 'static>(
    id_prefix: &str,
    sections: &[Value],
    skipped_type: Option<&str>,
    player: &Entity<Player>,
    cx: &mut Context<V>,
) -> (Vec<SectionView>, Vec<Subscription>) {
    let mut views = Vec::new();
    let mut subscriptions = Vec::new();
    for (index, section) in sections.iter().enumerate() {
        let items = section.list("items").to_vec();
        let section_type = section.text("sectionType").unwrap_or_default().to_string();
        if items.is_empty() || Some(section_type.as_str()) == skipped_type {
            continue;
        }
        let title = section.text("title").unwrap_or_default().to_string();
        let id = SharedString::from(format!("{id_prefix}-{index}"));
        let kinds: HashSet<&str> = items
            .iter()
            .map(item::item_type)
            .filter(|kind| !kind.is_empty())
            .collect();
        let is_mixed = kinds.len() > 1;
        let is_compact = section_type == "COMPACT_GRID_CARD" || title == "Recently played";
        let is_track_section = section_type == "TRACK_LIST" && !is_compact && !is_mixed;
        let view_all = section
            .text("apiPath")
            .filter(|_| section.flag("hasMore").unwrap_or(false))
            .map(|api_path| AppView::ViewAll {
                title: title.clone(),
                api_path: api_path.to_string(),
                artist_id: None,
            });
        if is_track_section || is_compact {
            let spec = GridSpec {
                title,
                section_type: (!is_mixed).then_some(section_type),
                items,
                view_all,
                kind: if is_compact {
                    GridKind::Compact
                } else {
                    GridKind::Tracks
                },
            };
            let player = player.clone();
            let grid = cx.new(|_| GridSection::new(id, spec, player));
            subscriptions.push(cx.subscribe(&grid, |_, _, event: &ViewSelected, cx| {
                cx.emit(ViewSelected(event.0.clone()))
            }));
            views.push(SectionView::Grid(grid));
        } else {
            let spec = RowSpec {
                title,
                header: section.object("header").cloned(),
                section_type: Some(section_type),
                items,
                view_all,
                artist_id: None,
                is_inset: false,
                has_play_buttons: true,
            };
            let player = player.clone();
            let row = cx.new(|_| CardRow::new(id, spec, player));
            subscriptions.push(cx.subscribe(&row, |_, _, event: &ViewSelected, cx| {
                cx.emit(ViewSelected(event.0.clone()))
            }));
            views.push(SectionView::Row(row));
        }
    }
    (views, subscriptions)
}
