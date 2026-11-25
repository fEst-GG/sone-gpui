use std::sync::Arc;

use gpui_kit::*;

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

pub(super) fn count_decoded_bytes(image: &RenderImage) -> usize {
    (0..image.frame_count())
        .filter_map(|index| image.as_bytes(index))
        .map(<[u8]>::len)
        .sum()
}

fn detect_image_format(bytes: &[u8]) -> ImageFormat {
    if bytes.starts_with(b"\x89PNG") {
        ImageFormat::Png
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ImageFormat::Webp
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
