#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
}

impl Hsv {
    pub fn from_hex(hex: &str) -> Self {
        let digits = hex.trim_start_matches('#');
        let channel = |range| {
            digits
                .get(range)
                .and_then(|text| u8::from_str_radix(text, 16).ok())
                .map_or(0., |channel| f32::from(channel) / 255.)
        };
        let (red, green, blue) = (channel(0..2), channel(2..4), channel(4..6));
        let max = red.max(green).max(blue);
        let delta = max - red.min(green).min(blue);
        let sector = if delta == 0. {
            0.
        } else if max == red {
            ((green - blue) / delta).rem_euclid(6.)
        } else if max == green {
            (blue - red) / delta + 2.
        } else {
            (red - green) / delta + 4.
        };
        Self {
            hue: sector * 60.,
            saturation: if max == 0. { 0. } else { delta / max },
            value: max,
        }
    }

    pub fn to_hex(self) -> String {
        let chroma = self.value * self.saturation;
        let offset = self.value - chroma;
        let second = chroma * (1. - ((self.hue / 60.) % 2. - 1.).abs());
        let (red, green, blue) = match (self.hue / 60.) as u32 {
            0 => (chroma, second, 0.),
            1 => (second, chroma, 0.),
            2 => (0., chroma, second),
            3 => (0., second, chroma),
            4 => (second, 0., chroma),
            _ => (chroma, 0., second),
        };
        let format = |channel: f32| format!("{:02x}", ((channel + offset) * 255.).round() as u8);
        format!("#{}{}{}", format(red), format(green), format(blue))
    }
}
