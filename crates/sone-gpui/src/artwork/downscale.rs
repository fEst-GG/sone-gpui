const CHANNEL_COUNT: usize = 4;

struct SourceSpan {
    start: usize,
    weights: Vec<f32>,
}

fn compute_spans(source_length: usize, target_length: usize) -> Vec<SourceSpan> {
    let ratio = source_length as f32 / target_length as f32;
    (0..target_length)
        .map(|index| {
            let from = index as f32 * ratio;
            let to = ((index + 1) as f32 * ratio).min(source_length as f32);
            let start = from as usize;
            let end = (to.ceil() as usize).clamp(start + 1, source_length);
            let overlap =
                |pixel: usize| (to.min((pixel + 1) as f32) - from.max(pixel as f32)) / (to - from);
            SourceSpan {
                start,
                weights: (start..end).map(overlap).collect(),
            }
        })
        .collect()
}

fn downscale_lines(
    source: &[f32],
    spans: &[SourceSpan],
    line_count: usize,
    pixel_stride: usize,
    line_stride: usize,
) -> Vec<f32> {
    let mut target = Vec::with_capacity(spans.len() * line_count * CHANNEL_COUNT);
    for line in 0..line_count {
        for span in spans {
            let mut sum = [0.; CHANNEL_COUNT];
            for (offset, weight) in span.weights.iter().enumerate() {
                let first = line * line_stride + (span.start + offset) * pixel_stride;
                let pixel = &source[first..first + CHANNEL_COUNT];
                for (total, value) in sum.iter_mut().zip(pixel) {
                    *total += value * weight;
                }
            }
            target.extend(sum);
        }
    }
    target
}

pub(super) fn downscale_bgra_to_rgba(
    bgra: &[u8],
    (width, height): (usize, usize),
    (target_width, target_height): (usize, usize),
) -> Vec<u8> {
    let premultiplied_pixels: Vec<f32> = bgra
        .as_chunks::<CHANNEL_COUNT>()
        .0
        .iter()
        .flat_map(|[blue, green, red, alpha]| {
            let opacity = f32::from(*alpha) / 255.;
            [
                f32::from(*red) * opacity,
                f32::from(*green) * opacity,
                f32::from(*blue) * opacity,
                f32::from(*alpha),
            ]
        })
        .collect();
    let columns = downscale_lines(
        &premultiplied_pixels,
        &compute_spans(height, target_height),
        width,
        width * CHANNEL_COUNT,
        CHANNEL_COUNT,
    );
    let pixels = downscale_lines(
        &columns,
        &compute_spans(width, target_width),
        target_height,
        target_height * CHANNEL_COUNT,
        CHANNEL_COUNT,
    );
    pixels
        .as_chunks::<CHANNEL_COUNT>()
        .0
        .iter()
        .flat_map(|[red, green, blue, alpha]| {
            let opacity = if *alpha > 0. { alpha / 255. } else { 1. };
            [red / opacity, green / opacity, blue / opacity, *alpha]
                .map(|value| value.round() as u8)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::downscale_bgra_to_rgba;

    const SIDE: usize = 160;
    const TARGET_SIDE: usize = 64;

    fn make_stripes(period: usize) -> Vec<u8> {
        (0..SIDE * SIDE)
            .flat_map(|index| match (index % SIDE) % period < period / 2 {
                true => [255, 255, 255, 255],
                false => [0, 0, 0, 255],
            })
            .collect()
    }

    fn sample_bilinear(bgra: &[u8]) -> Vec<f32> {
        let ratio = SIDE as f32 / TARGET_SIDE as f32;
        (0..TARGET_SIDE)
            .map(|column| {
                let position = (column as f32 + 0.5) * ratio - 0.5;
                let left = position.floor();
                let value = |pixel: f32| f32::from(bgra[(pixel as usize).min(SIDE - 1) * 4]);
                let mix = position - left;
                value(left) * (1. - mix) + value(left + 1.) * mix
            })
            .collect()
    }

    fn downscale_row(bgra: &[u8]) -> Vec<f32> {
        let rgba = downscale_bgra_to_rgba(bgra, (SIDE, SIDE), (TARGET_SIDE, TARGET_SIDE));
        rgba.chunks(4)
            .take(TARGET_SIDE)
            .map(|pixel| f32::from(pixel[0]))
            .collect()
    }

    fn compute_contrast(row: &[f32]) -> f32 {
        let mean = row.iter().sum::<f32>() / row.len() as f32;
        let variance = row.iter().map(|value| (value - mean).powi(2)).sum::<f32>();
        (variance / row.len() as f32).sqrt()
    }

    #[test]
    fn detail_finer_than_the_target_fades_instead_of_aliasing_like_the_gpu_minification() {
        let stripes = make_stripes(2);
        let downscaled_contrast = compute_contrast(&downscale_row(&stripes));
        let sampled_contrast = compute_contrast(&sample_bilinear(&stripes));
        assert!(
            downscaled_contrast < 0.5 * sampled_contrast,
            "{downscaled_contrast} against {sampled_contrast}"
        );
    }

    #[test]
    fn detail_the_target_can_hold_stays_as_sharp_as_with_the_gpu_minification() {
        let stripes = make_stripes(20);
        let downscaled_contrast = compute_contrast(&downscale_row(&stripes));
        let sampled_contrast = compute_contrast(&sample_bilinear(&stripes));
        assert!(
            downscaled_contrast > 0.95 * sampled_contrast,
            "{downscaled_contrast} against {sampled_contrast}"
        );
    }

    #[test]
    fn the_channels_turn_from_bgra_to_rgba() {
        let bgra = [10, 20, 30, 255].repeat(16);
        let rgba = downscale_bgra_to_rgba(&bgra, (4, 4), (2, 2));
        assert_eq!(rgba, [30, 20, 10, 255].repeat(4));
    }

    #[test]
    fn a_transparent_pixel_does_not_tint_its_neighbor() {
        let bgra = [[0, 0, 255, 255], [255, 255, 255, 0]].concat();
        assert_eq!(
            downscale_bgra_to_rgba(&bgra, (2, 1), (1, 1)),
            [255, 0, 0, 128]
        );
    }

    #[test]
    fn a_pixel_is_shared_between_the_targets_it_overlaps() {
        let bgra = [0u8, 90, 240]
            .map(|value| [value, value, value, 255])
            .concat();
        let rgba = downscale_bgra_to_rgba(&bgra, (3, 1), (2, 1));
        assert_eq!([rgba[0], rgba[4]], [30, 190]);
    }
}
