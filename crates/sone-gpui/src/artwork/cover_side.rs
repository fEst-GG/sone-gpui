use gpui_kit::{Pixels, Window};

const SIDES: [u32; 8] = [64, 96, 128, 192, 256, 384, 512, 768];
const ROUNDING_TOLERANCE: f32 = 0.01;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CoverSide(pub(super) u32);

impl CoverSide {
    pub(super) const FULL: Self = Self(u32::MAX);

    pub(super) fn for_length(length: Pixels, window: &Window) -> Self {
        Self::round_up(f32::from(length) * window.scale_factor())
    }

    fn round_up(device_pixels: f32) -> Self {
        let pixels = (device_pixels - ROUNDING_TOLERANCE).ceil() as u32;
        let side = SIDES.into_iter().find(|side| *side >= pixels);
        side.map_or(Self::FULL, Self)
    }
}

#[cfg(test)]
mod tests {
    use super::CoverSide;

    #[test]
    fn a_length_rounds_up_to_the_next_side_and_past_the_last_to_the_full_image() {
        let sides = [40., 48., 56., 64., 64.005, 70.4, 190., 768., 769.];
        let expected = [64, 64, 64, 64, 64, 96, 192, 768, u32::MAX];
        assert_eq!(sides.map(|length| CoverSide::round_up(length).0), expected);
    }
}
