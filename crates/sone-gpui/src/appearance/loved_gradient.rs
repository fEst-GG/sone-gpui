use std::sync::{Arc, OnceLock};

use gpui_kit::*;

use crate::artwork::round_corners;

const SIDE: usize = 128;
const DARKEN: f32 = 0.95;
const STOPS: [(f32, [u8; 3]); 3] = [
    (0., [0x45, 0x0a, 0xf5]),
    (0.5, [0x8e, 0x2d, 0xe2]),
    (1., [0x00, 0xd2, 0xff]),
];

fn to_linear(channel: u8) -> f32 {
    let value = f32::from(channel) / 255.;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(linear: f32) -> f32 {
    let value = linear.clamp(0., 1.);
    if value <= 0.003_130_8 {
        12.92 * value
    } else {
        1.055 * value.powf(1. / 2.4) - 0.055
    }
}

fn to_oklab(color: [u8; 3]) -> [f32; 3] {
    let [red, green, blue] = color.map(to_linear);
    let long = (0.412_221_46 * red + 0.536_332_55 * green + 0.051_445_995 * blue).cbrt();
    let medium = (0.211_903_5 * red + 0.680_699_5 * green + 0.107_396_96 * blue).cbrt();
    let short = (0.088_302_46 * red + 0.281_718_85 * green + 0.629_978_7 * blue).cbrt();
    [
        0.210_454_26 * long + 0.793_617_8 * medium - 0.004_072_047 * short,
        1.977_998_5 * long - 2.428_592_2 * medium + 0.450_593_7 * short,
        0.025_904_037 * long + 0.782_771_77 * medium - 0.808_675_77 * short,
    ]
}

fn from_oklab([lightness, a, b]: [f32; 3]) -> [u8; 3] {
    let long = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let medium = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let short = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * long - 3.307_711_6 * medium + 0.230_969_93 * short,
        -1.268_438 * long + 2.609_757_4 * medium - 0.341_319_4 * short,
        -0.004_196_086 * long - 0.703_418_6 * medium + 1.707_614_7 * short,
    ]
    .map(|linear| (to_srgb(linear) * DARKEN * 255.).round() as u8)
}

fn sample_color(position: f32) -> [u8; 3] {
    let upper = STOPS
        .iter()
        .position(|(stop, _)| *stop >= position)
        .unwrap_or(STOPS.len() - 1)
        .max(1);
    let (from_stop, from) = STOPS[upper - 1];
    let (to_stop, to) = STOPS[upper];
    let mix = ((position - from_stop) / (to_stop - from_stop)).clamp(0., 1.);
    let (from, to) = (to_oklab(from), to_oklab(to));
    from_oklab([0, 1, 2].map(|channel| from[channel] + (to[channel] - from[channel]) * mix))
}

fn encode_bmp() -> Vec<u8> {
    let row_size = SIDE * 3;
    let pixel_bytes = row_size * SIDE;
    let mut bytes = Vec::with_capacity(54 + pixel_bytes);
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&((54 + pixel_bytes) as u32).to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&(SIDE as i32).to_le_bytes());
    bytes.extend_from_slice(&(-(SIDE as i32)).to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&24u16.to_le_bytes());
    bytes.extend_from_slice(&[0; 24]);
    for row in 0..SIDE {
        for column in 0..SIDE {
            let position = (row + column) as f32 / (2 * (SIDE - 1)) as f32;
            let [red, green, blue] = sample_color(position);
            bytes.extend_from_slice(&[blue, green, red]);
        }
    }
    bytes
}

fn load_gradient_image() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE
        .get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Bmp, encode_bmp())))
        .clone()
}

pub fn render_loved_icon(heart_size: f32, corners: Corners<Pixels>) -> Div {
    div()
        .relative()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(render_loved_gradient(corners).absolute().inset_0())
        .child(
            svg()
                .path("icons/heart-filled.svg")
                .size(px(heart_size))
                .text_color(white()),
        )
}

fn render_loved_gradient(corners: Corners<Pixels>) -> Img {
    round_corners(
        img(ImageSource::Image(load_gradient_image())).size_full(),
        corners,
    )
    .object_fit(ObjectFit::Fill)
}

#[cfg(test)]
mod tests {
    use super::{encode_bmp, sample_color, SIDE};

    #[test]
    fn the_gradient_runs_through_its_three_stops_corner_to_corner() {
        assert_eq!(sample_color(0.), [66, 10, 233]);
        assert_eq!(sample_color(0.5), [135, 43, 215]);
        assert_eq!(sample_color(1.), [0, 199, 242]);
    }

    #[test]
    fn the_bitmap_has_the_header_and_pixels_it_declares() {
        let bytes = encode_bmp();
        assert_eq!(&bytes[..2], b"BM");
        assert_eq!(bytes.len(), 54 + SIDE * SIDE * 3);
        assert_eq!(&bytes[54..57], &[233, 10, 66]);
    }
}
