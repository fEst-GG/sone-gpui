use gpui_kit::*;

use super::style::{ACTIVE_SIZE, LINE_GAP, ROW_HEIGHT};
use crate::appearance::{TypeRole, UI_FONT_FAMILY};
use crate::lyrics::{wrap_rows, LrcLine};

pub const COLUMN_PADDING: f32 = 40.;
pub const BOTTOM_SPACER: f32 = 160.;
pub const PROVIDER_TEXT_HEIGHT: f32 = 16.5;
pub const PROVIDER_PADDING: f32 = 16.;

pub struct LyricsLayout {
    width: f32,
    pub rows: Vec<Vec<SharedString>>,
    tops: Vec<f32>,
    heights: Vec<f32>,
    has_provider: bool,
}

impl LyricsLayout {
    pub fn measure(lines: &[LrcLine], has_provider: bool, width: f32, cx: &App) -> Self {
        let mut font = font(UI_FONT_FAMILY);
        font.weight = TypeRole::LabelMedium.emphasized_weight();
        let rows: Vec<Vec<SharedString>> = lines
            .iter()
            .map(|line| wrap_rows(&line.text, &font, px(ACTIVE_SIZE), px(width), cx))
            .collect();
        let mut tops = Vec::with_capacity(rows.len());
        let mut heights = Vec::with_capacity(rows.len());
        let mut top = 0.;
        for line_rows in &rows {
            let height = line_rows.len() as f32 * ROW_HEIGHT;
            tops.push(top);
            heights.push(height);
            top += height + LINE_GAP;
        }
        Self {
            width,
            rows,
            tops,
            heights,
            has_provider,
        }
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn content_height(&self) -> f32 {
        let lines = self
            .heights
            .iter()
            .map(|height| height + LINE_GAP)
            .sum::<f32>();
        let provider = if self.has_provider {
            PROVIDER_TEXT_HEIGHT + PROVIDER_PADDING + LINE_GAP
        } else {
            0.
        };
        COLUMN_PADDING + lines + BOTTOM_SPACER + provider + COLUMN_PADDING
    }

    pub fn compute_scroll_top(&self, index: usize, viewport_height: f32) -> f32 {
        let center = COLUMN_PADDING + self.tops[index] + self.heights[index] / 2.;
        let max_top = (self.content_height() - viewport_height).max(0.);
        (center - viewport_height / 2.).clamp(0., max_top)
    }
}
