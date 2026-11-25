use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::*;

use super::cache::{Artwork, ArtworkCache};
use super::png::encode_rgba_png;

pub(super) const BAKE_WIDTH: usize = 128;
const BLUR_RADIUS: usize = 5;
const SATURATION: f32 = 1.2;
const MAX_ENTRIES: usize = 64;

struct BackdropEntry {
    image: Option<Arc<Image>>,
    last_used: u64,
}

#[derive(Default)]
pub struct BackdropCache {
    entries: HashMap<SharedString, BackdropEntry>,
    use_counter: u64,
}

impl Global for BackdropCache {}

impl BackdropCache {
    fn insert(&mut self, url: SharedString, image: Option<Arc<Image>>) {
        self.use_counter += 1;
        if self.entries.len() >= MAX_ENTRIES {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(url, _)| url.clone());
            if let Some(oldest) = oldest {
                self.entries.remove(&oldest);
            }
        }
        self.entries.insert(
            url,
            BackdropEntry {
                image,
                last_used: self.use_counter,
            },
        );
    }
}

pub fn lookup_backdrop(url: &SharedString, cx: &mut App) -> Option<Arc<Image>> {
    lookup_baked(url, url.clone(), bake_blurred, cx)
}

pub(super) fn lookup_baked(
    url: &SharedString,
    key: SharedString,
    bake: impl FnOnce(&[u8], usize, usize) -> Option<(Vec<u8>, usize, usize)> + Send + 'static,
    cx: &mut App,
) -> Option<Arc<Image>> {
    cx.default_global::<BackdropCache>().use_counter += 1;
    let counter = cx.global::<BackdropCache>().use_counter;
    if let Some(entry) = cx.global_mut::<BackdropCache>().entries.get_mut(&key) {
        entry.last_used = counter;
        return entry.image.clone();
    }
    let Artwork::Ready(cover) = ArtworkCache::lookup(url, cx) else {
        return None;
    };
    cx.global_mut::<BackdropCache>().insert(key.clone(), None);
    let renderer = cx.svg_renderer();
    let backdrop = cx.background_spawn(async move {
        let image = (*cover).clone();
        let pixels = image.to_image_data(renderer).ok()?;
        let size = pixels.size(0);
        let bytes = pixels.as_bytes(0)?;
        let (rgba, width, height) = bake(bytes, size.width.0 as usize, size.height.0 as usize)?;
        let png = encode_rgba_png(&rgba, width as u32, height as u32);
        Some(Arc::new(Image::from_bytes(ImageFormat::Png, png)))
    });
    cx.spawn(async move |cx| {
        let image = backdrop.await;
        cx.update(|cx| {
            cx.global_mut::<BackdropCache>().insert(key, image);
            cx.refresh_windows();
        });
    })
    .detach();
    None
}

pub(super) fn downscale(
    bgra: &[u8],
    width: usize,
    height: usize,
    target_width: usize,
) -> (Vec<u8>, usize) {
    let target_height = ((target_width * height) as f32 / width as f32)
        .round()
        .max(1.) as usize;
    let mut out = vec![0u8; target_width * target_height * 4];
    for ty in 0..target_height {
        let y0 = ty * height / target_height;
        let y1 = ((ty + 1) * height / target_height).max(y0 + 1);
        for tx in 0..target_width {
            let x0 = tx * width / target_width;
            let x1 = ((tx + 1) * width / target_width).max(x0 + 1);
            let mut sum = [0u32; 3];
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = (y * width + x) * 4;
                    sum[0] += bgra[p + 2] as u32;
                    sum[1] += bgra[p + 1] as u32;
                    sum[2] += bgra[p] as u32;
                }
            }
            let count = ((y1 - y0) * (x1 - x0)) as u32;
            let o = (ty * target_width + tx) * 4;
            for channel in 0..3 {
                out[o + channel] = ((sum[channel] + count / 2) / count) as u8;
            }
            out[o + 3] = 255;
        }
    }
    (out, target_height)
}

pub(super) fn saturate(rgba: &mut [u8], amount: f32) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let [r, g, b] = [pixel[0] as f32, pixel[1] as f32, pixel[2] as f32];
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        for (slot, value) in pixel[..3].iter_mut().zip([r, g, b]) {
            *slot = (luma + (value - luma) * amount).clamp(0., 255.).round() as u8;
        }
    }
}

pub(super) fn box_blur_pass(
    data: &mut [u8],
    width: usize,
    height: usize,
    radius: usize,
    is_horizontal: bool,
) {
    let divisor = (radius * 2 + 1) as f32;
    let (length, count) = if is_horizontal {
        (width, height)
    } else {
        (height, width)
    };
    let stride = if is_horizontal { 4 } else { width * 4 };
    let line_step = if is_horizontal { width * 4 } else { 4 };
    let clamp = |index: isize| index.clamp(0, length as isize - 1) as usize;
    let mut line = vec![0f32; length * 4];
    for l in 0..count {
        let base = l * line_step;
        let mut sum = [0f32; 4];
        for i in -(radius as isize)..=(radius as isize) {
            let p = base + clamp(i) * stride;
            for c in 0..4 {
                sum[c] += data[p + c] as f32;
            }
        }
        for x in 0..length {
            for c in 0..4 {
                line[x * 4 + c] = sum[c] / divisor;
            }
            let out = base + clamp(x as isize - radius as isize) * stride;
            let entering_index = base + clamp(x as isize + radius as isize + 1) * stride;
            for c in 0..4 {
                sum[c] += data[entering_index + c] as f32 - data[out + c] as f32;
            }
        }
        for x in 0..length {
            for c in 0..4 {
                data[base + x * stride + c] = line[x * 4 + c].round() as u8;
            }
        }
    }
}

fn bake_blurred(bgra: &[u8], width: usize, height: usize) -> Option<(Vec<u8>, usize, usize)> {
    if width == 0 || height == 0 || bgra.len() < width * height * 4 {
        return None;
    }
    let (mut thumbnail, thumbnail_height) = downscale(bgra, width, height, BAKE_WIDTH);
    saturate(&mut thumbnail, SATURATION);
    let pad = 3 * BLUR_RADIUS;
    let (padded_width, padded_height) = (BAKE_WIDTH + 2 * pad, thumbnail_height + 2 * pad);
    let mut padded_pixels = vec![0u8; padded_width * padded_height * 4];
    for y in 0..thumbnail_height {
        let from = y * BAKE_WIDTH * 4;
        let to = ((y + pad) * padded_width + pad) * 4;
        padded_pixels[to..to + BAKE_WIDTH * 4]
            .copy_from_slice(&thumbnail[from..from + BAKE_WIDTH * 4]);
    }
    for _ in 0..3 {
        box_blur_pass(
            &mut padded_pixels,
            padded_width,
            padded_height,
            BLUR_RADIUS,
            true,
        );
        box_blur_pass(
            &mut padded_pixels,
            padded_width,
            padded_height,
            BLUR_RADIUS,
            false,
        );
    }
    for y in 0..thumbnail_height {
        for x in 0..BAKE_WIDTH {
            let i = ((y + pad) * padded_width + x + pad) * 4;
            let o = (y * BAKE_WIDTH + x) * 4;
            let alpha = padded_pixels[i + 3];
            let scale = if alpha > 0 { 255. / alpha as f32 } else { 0. };
            for c in 0..3 {
                thumbnail[o + c] = (padded_pixels[i + c] as f32 * scale)
                    .clamp(0., 255.)
                    .round() as u8;
            }
            thumbnail[o + 3] = alpha;
        }
    }
    Some((thumbnail, BAKE_WIDTH, thumbnail_height))
}

#[cfg(test)]
mod tests {
    use super::bake_blurred;

    fn build_flat_cover(width: usize, height: usize, bgra: [u8; 4]) -> Vec<u8> {
        bgra.iter()
            .copied()
            .cycle()
            .take(width * height * 4)
            .collect()
    }

    #[test]
    fn a_flat_cover_stays_flat_inside_and_fades_out_at_the_edges() {
        let (rgba, width, height) =
            bake_blurred(&build_flat_cover(256, 256, [40, 80, 120, 255]), 256, 256).expect("bakes");
        assert_eq!((width, height), (128, 128));
        let at = |x: usize, y: usize| &rgba[(y * width + x) * 4..(y * width + x) * 4 + 4];
        assert_eq!(&at(64, 64)[3], &255);
        assert!(at(0, 0)[3] < 200, "corner alpha {}", at(0, 0)[3]);
        let center = at(64, 64);
        assert!(center[0] >= 118 && center[0] <= 130, "red {}", center[0]);
        assert!(center[0] > center[2], "straight color keeps its hue");
    }

    #[test]
    fn the_baked_height_follows_the_cover_aspect() {
        let (_, width, height) =
            bake_blurred(&build_flat_cover(400, 200, [0, 0, 0, 255]), 400, 200).unwrap();
        assert_eq!((width, height), (128, 64));
    }

    #[test]
    fn a_truncated_buffer_is_rejected() {
        assert!(bake_blurred(&[0; 16], 10, 10).is_none());
    }
}
