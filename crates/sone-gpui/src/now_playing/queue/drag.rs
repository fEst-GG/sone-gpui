use std::time::Instant;

use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

const EDGE_ZONE: f32 = 40.;
const MAX_SCROLL_SPEED: f32 = 900.;

#[derive(Clone)]
pub struct DraggedRow {
    pub qid: u64,
    pub title: SharedString,
    pub width: Pixels,
}

pub struct DragGhost {
    row: DraggedRow,
    theme: DerivedTheme,
}

impl DragGhost {
    pub fn new(row: DraggedRow, theme: DerivedTheme) -> Self {
        Self { row, theme }
    }
}

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(self.row.width)
            .h(px(40.))
            .px_3()
            .flex()
            .items_center()
            .rounded_md()
            .opacity(0.8)
            .bg(self.theme.bg_surface)
            .text_size(px(13.))
            .font_weight(TypeRole::LabelMedium.weight())
            .text_color(self.theme.text_primary)
            .child(self.row.title.clone())
    }
}

pub struct DragState {
    pub qid: u64,
    pub source_index: usize,
    pub target: Option<usize>,
    pub pointer: Option<Point<Pixels>>,
    pub viewport: Bounds<Pixels>,
    pub last_tick: Instant,
}

impl DragState {
    pub fn new(qid: u64, source_index: usize, now: Instant) -> Self {
        Self {
            qid,
            source_index,
            target: None,
            pointer: None,
            viewport: Bounds::default(),
            last_tick: now,
        }
    }

    pub fn has_indicator_above(&self, index: usize) -> bool {
        self.target == Some(index) && self.source_index > index
    }

    pub fn has_indicator_below(&self, index: usize) -> bool {
        self.target == Some(index) && self.source_index < index
    }
}

pub fn edge_scroll_speed(pointer_y: f32, viewport_height: f32) -> f32 {
    let zone = EDGE_ZONE.min(viewport_height / 2.);
    if pointer_y < zone {
        -(zone - pointer_y.max(0.)) / zone * MAX_SCROLL_SPEED
    } else if pointer_y > viewport_height - zone {
        (pointer_y.min(viewport_height) - (viewport_height - zone)) / zone * MAX_SCROLL_SPEED
    } else {
        0.
    }
}

#[cfg(test)]
mod tests {
    use super::edge_scroll_speed;

    #[test]
    fn the_list_scrolls_faster_the_closer_the_pointer_is_to_an_edge() {
        assert_eq!(edge_scroll_speed(300., 600.), 0.);
        assert!(edge_scroll_speed(20., 600.) < 0.);
        assert!(edge_scroll_speed(0., 600.) < edge_scroll_speed(20., 600.));
        assert!(edge_scroll_speed(580., 600.) > 0.);
        assert!(edge_scroll_speed(600., 600.) > edge_scroll_speed(580., 600.));
    }
}
