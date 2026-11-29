use gpui_kit::*;

#[derive(Default)]
pub struct ScrollAnchor {
    heights: Vec<f32>,
}

impl ScrollAnchor {
    pub fn follow(&mut self, sizes: &[Size<Pixels>], first_row: usize, handle: &ScrollHandle) {
        let heights: Vec<f32> = sizes.iter().map(|size| f32::from(size.height)).collect();
        let previous = std::mem::replace(&mut self.heights, heights);
        let offset = handle.offset();
        let scrolled = -f32::from(offset.y);
        if scrolled <= 0. || previous.len() != self.heights.len() || first_row > previous.len() {
            return;
        }
        let shift = row_shift(&previous, &self.heights, first_row, scrolled);
        if shift != 0. {
            handle.set_offset(point(offset.x, px((-scrolled - shift).min(0.))));
        }
    }
}

fn row_shift(previous: &[f32], current: &[f32], first_row: usize, scrolled: f32) -> f32 {
    let mut previous_top: f32 = previous[..first_row].iter().sum();
    let mut current_top: f32 = current[..first_row].iter().sum();
    for (previous_height, current_height) in previous[first_row..].iter().zip(&current[first_row..])
    {
        if previous_top + previous_height > scrolled {
            return current_top - previous_top;
        }
        previous_top += previous_height;
        current_top += current_height;
    }
    0.
}

#[cfg(test)]
mod tests {
    use super::row_shift;

    #[test]
    fn the_first_visible_row_keeps_its_place_when_the_header_shrinks() {
        let previous = [300., 40., 40., 56., 56., 56.];
        let current = [210., 40., 40., 56., 56., 56.];
        let cases = [(150., -90.), (396., -90.), (460., -90.)];
        for (scrolled, expected) in cases {
            assert_eq!(row_shift(&previous, &current, 3, scrolled), expected);
        }
    }

    #[test]
    fn the_shift_follows_rows_that_change_their_own_height() {
        let previous = [100., 50., 50., 40., 40., 40.];
        let current = [100., 50., 50., 30., 30., 30.];
        assert_eq!(row_shift(&previous, &current, 3, 300.), -20.);
    }
}
