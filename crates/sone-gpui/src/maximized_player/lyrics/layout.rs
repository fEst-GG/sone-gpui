use gpui_kit::*;

use crate::appearance::{TypeRole, UI_FONT_FAMILY};
use crate::lyrics::{wrap_rows, LrcLine};

const FADE_IN_END: f32 = 0.5;
const FADE_OUT_START: f32 = 0.8;

pub struct RowLayout {
    width: f32,
    pub line_size: f32,
    pub line_height: f32,
    pub rows: Vec<Vec<SharedString>>,
    tops: Vec<f32>,
}

impl RowLayout {
    pub fn measure(
        lines: &[LrcLine],
        width: f32,
        line_size: f32,
        line_height: f32,
        cx: &App,
    ) -> Self {
        let mut font = font(UI_FONT_FAMILY);
        font.weight = TypeRole::LabelMedium.emphasized_weight();
        let rows: Vec<Vec<SharedString>> = lines
            .iter()
            .map(|line| wrap_rows(&line.text, &font, px(line_size), px(width), cx))
            .collect();
        let mut tops = Vec::with_capacity(rows.len());
        let mut top = 0.;
        for line_rows in &rows {
            tops.push(top);
            top += line_rows.len() as f32 * line_height;
        }
        Self {
            width,
            line_size,
            line_height,
            rows,
            tops,
        }
    }

    pub fn fits(&self, width: f32, line_size: f32) -> bool {
        (self.width - width).abs() < 0.5 && self.line_size == line_size
    }

    pub fn top_of(&self, index: usize) -> f32 {
        self.tops[index]
    }

    pub fn scroll_top_for(&self, index: usize) -> f32 {
        self.tops[index] + self.rows[index].len() as f32 * self.line_height / 2.
    }
}

pub fn mask_alpha(position: f32) -> f32 {
    if !(0. ..=1.).contains(&position) {
        return 0.;
    }
    if position < FADE_IN_END {
        position / FADE_IN_END
    } else if position <= FADE_OUT_START {
        1.
    } else {
        (1. - position) / (1. - FADE_OUT_START)
    }
}

#[cfg(test)]
mod tests {
    use super::mask_alpha;

    #[test]
    fn the_mask_fades_in_to_the_middle_holds_to_four_fifths_and_fades_out() {
        let cases = [
            (0., 0.),
            (0.25, 0.5),
            (0.5, 1.),
            (0.8, 1.),
            (0.9, 0.5),
            (1., 0.),
            (-0.1, 0.),
            (1.1, 0.),
        ];
        for (position, alpha) in cases {
            assert!(
                (mask_alpha(position) - alpha).abs() < 0.001,
                "{position}: {}",
                mask_alpha(position)
            );
        }
    }
}
