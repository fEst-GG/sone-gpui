use std::sync::Arc;

use gpui_kit::*;

use super::backdrop::{box_blur_pass, downscale, lookup_baked, saturate, BAKE_WIDTH};

const PLAYER_BLUR_CSS_PIXELS: f32 = 40.;
const PLAYER_COVER_SCALE: f32 = 1.1;
const LIGHT_BRIGHTNESS: f32 = 1.6;
const LIGHT_SATURATION: f32 = 0.5;

pub fn lookup_player_backdrop(
    url: &SharedString,
    longest_side: f32,
    is_dark: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<Arc<RenderImage>> {
    let radius = player_blur_radius(longest_side);
    let key = SharedString::from(format!("{url}#player-{radius}-{is_dark}"));
    lookup_baked(
        url,
        key,
        move |bgra, width, height| bake_player_backdrop(bgra, width, height, radius, is_dark),
        window,
        cx,
    )
}

fn player_blur_radius(longest_side: f32) -> usize {
    let baked_pixel_css = longest_side.max(1.) * PLAYER_COVER_SCALE / BAKE_WIDTH as f32;
    (PLAYER_BLUR_CSS_PIXELS / baked_pixel_css).round().max(1.) as usize
}

fn bake_player_backdrop(
    bgra: &[u8],
    width: usize,
    height: usize,
    radius: usize,
    is_dark: bool,
) -> Option<(Vec<u8>, usize, usize)> {
    if width == 0 || height == 0 || bgra.len() < width * height * 4 {
        return None;
    }
    let (mut pixels, baked_height) = downscale(bgra, width, height, BAKE_WIDTH);
    for _ in 0..3 {
        box_blur_pass(&mut pixels, BAKE_WIDTH, baked_height, radius, true);
        box_blur_pass(&mut pixels, BAKE_WIDTH, baked_height, radius, false);
    }
    if !is_dark {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            for channel in &mut pixel[..3] {
                *channel = (f32::from(*channel) * LIGHT_BRIGHTNESS).min(255.) as u8;
            }
        }
        saturate(&mut pixels, LIGHT_SATURATION);
    }
    Some((pixels, BAKE_WIDTH, baked_height))
}

#[cfg(test)]
mod tests {
    use super::{bake_player_backdrop, player_blur_radius};

    fn build_flat_cover(width: usize, height: usize, bgra: [u8; 4]) -> Vec<u8> {
        bgra.iter()
            .copied()
            .cycle()
            .take(width * height * 4)
            .collect()
    }

    #[test]
    fn the_player_backdrop_stays_opaque_to_the_edges_and_a_light_one_is_brighter_and_grayer() {
        let cover = build_flat_cover(256, 256, [40, 80, 120, 255]);
        let (dark, width, _) = bake_player_backdrop(&cover, 256, 256, 3, true).unwrap();
        assert_eq!(&dark[3..4], &[255]);
        assert_eq!(dark[(width * 127 + 127) * 4 + 3], 255);
        let (light, _, _) = bake_player_backdrop(&cover, 256, 256, 3, false).unwrap();
        let center = (width * 64 + 64) * 4;
        assert!(light[center + 2] > dark[center + 2]);
        let grey = build_flat_cover(256, 256, [100, 100, 100, 255]);
        let (dark_grey, ..) = bake_player_backdrop(&grey, 256, 256, 3, true).unwrap();
        let (light_grey, ..) = bake_player_backdrop(&grey, 256, 256, 3, false).unwrap();
        assert!(light_grey[center] > dark_grey[center]);
        let spread = |pixel: &[u8]| (i32::from(pixel[2]) - i32::from(pixel[0])).abs();
        assert!(spread(&light[center..]) * 2 < spread(&dark[center..]) * 3);
    }

    #[test]
    fn a_wider_window_blurs_less_baked_pixels() {
        assert!(player_blur_radius(800.) > player_blur_radius(2560.));
        assert_eq!(player_blur_radius(1e9), 1);
    }
}
