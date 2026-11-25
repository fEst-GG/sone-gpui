use std::sync::Arc;

use gpui_kit::*;

use super::cover_side::CoverSide;
use super::downscale::downscale_bgra_to_rgba;

pub(super) struct DecodedImage {
    pub(super) image: Arc<RenderImage>,
    pub(super) side: CoverSide,
}

impl DecodedImage {
    pub(super) fn full(image: Arc<RenderImage>) -> Self {
        Self {
            image,
            side: CoverSide::FULL,
        }
    }

    pub(super) fn size_bytes(&self) -> usize {
        (0..self.image.frame_count())
            .filter_map(|index| self.image.as_bytes(index))
            .map(<[u8]>::len)
            .sum()
    }
}

pub(super) fn decode_cover(
    bytes: Vec<u8>,
    side: CoverSide,
    renderer: SvgRenderer,
) -> Result<DecodedImage, String> {
    let image = decode_image(bytes, renderer.clone())?;
    let size = image.size(0);
    let (width, height) = (size.width.0 as usize, size.height.0 as usize);
    let target_side = side.0 as usize;
    if image.frame_count() > 1 || width.min(height) <= target_side {
        return Ok(DecodedImage::full(image));
    }
    let scale = target_side as f32 / width.min(height) as f32;
    let target_width = (width as f32 * scale).round() as usize;
    let target_height = (height as f32 * scale).round() as usize;
    let bgra = image.as_bytes(0).ok_or("the image has no frames")?;
    let rgba = downscale_bgra_to_rgba(bgra, (width, height), (target_width, target_height));
    let downscaled_image = decode_image(
        encode_rgba_pam(&rgba, target_width, target_height),
        renderer,
    )?;
    Ok(DecodedImage {
        image: downscaled_image,
        side,
    })
}

pub(super) fn decode_image(
    bytes: Vec<u8>,
    renderer: SvgRenderer,
) -> Result<Arc<RenderImage>, String> {
    let image = Image::from_bytes(detect_image_format(&bytes), bytes);
    let decoded_image = image.to_image_data(renderer).map_err(|e| e.to_string())?;
    match decoded_image.frame_count() {
        0 => Err("the image has no frames".into()),
        _ => Ok(decoded_image),
    }
}

fn encode_rgba_pam(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
    let header = format!(
        "P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
    );
    [header.as_bytes(), rgba].concat()
}

fn detect_image_format(bytes: &[u8]) -> ImageFormat {
    if bytes.starts_with(b"\x89PNG") {
        ImageFormat::Png
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ImageFormat::Webp
    } else if bytes.starts_with(b"P7\n") {
        ImageFormat::Pnm
    } else {
        ImageFormat::Jpeg
    }
}

#[cfg(test)]
mod tests {
    use super::detect_image_format;
    use gpui_kit::ImageFormat;

    #[test]
    fn the_image_format_comes_from_the_bytes() {
        assert_eq!(detect_image_format(b"\x89PNG\r\n\x1a\n"), ImageFormat::Png);
        assert_eq!(
            detect_image_format(b"RIFF\0\0\0\0WEBPVP8 "),
            ImageFormat::Webp
        );
        assert_eq!(
            detect_image_format(&[0xff, 0xd8, 0xff, 0xe0]),
            ImageFormat::Jpeg
        );
    }
}
