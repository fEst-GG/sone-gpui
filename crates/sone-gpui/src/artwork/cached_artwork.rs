use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::RenderImage;

use super::cover_side::CoverSide;
use super::decode::DecodedImage;

pub(super) const RETRY_DELAY: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub(super) enum Artwork {
    Pending,
    Ready(Arc<RenderImage>),
    Unavailable,
}

#[derive(Default)]
pub(super) struct CachedArtwork {
    decoded_image: Option<DecodedImage>,
    wanted_side: CoverSide,
    pub(super) is_loading: bool,
    retry_at: Option<Instant>,
    pub(super) last_used: u64,
}

impl CachedArtwork {
    pub(super) fn artwork(&self) -> Artwork {
        match (&self.decoded_image, self.retry_at) {
            (Some(decoded_image), _) => Artwork::Ready(decoded_image.image.clone()),
            (None, Some(_)) => Artwork::Unavailable,
            (None, None) => Artwork::Pending,
        }
    }

    pub(super) fn image(&self) -> Option<&Arc<RenderImage>> {
        self.decoded_image
            .as_ref()
            .map(|decoded_image| &decoded_image.image)
    }

    pub(super) fn decoded_bytes(&self) -> usize {
        self.decoded_image
            .as_ref()
            .map_or(0, |decoded_image| decoded_image.size_bytes())
    }

    pub(super) fn wanted_side(&self) -> CoverSide {
        self.wanted_side
    }

    pub(super) fn awaits_retry(&self) -> bool {
        self.retry_at.is_some()
    }

    pub(super) fn begin_load(&mut self, side: CoverSide) -> bool {
        self.wanted_side = self.wanted_side.max(side);
        let is_decoded = self
            .decoded_image
            .as_ref()
            .is_some_and(|decoded_image| decoded_image.side >= side);
        let is_waiting = self.retry_at.is_some_and(|at| Instant::now() < at);
        if is_decoded || self.is_loading || is_waiting {
            return false;
        }
        self.retry_at = None;
        self.is_loading = true;
        true
    }

    pub(super) fn finish_load(&mut self, result: Result<DecodedImage, String>) {
        self.is_loading = false;
        match result {
            Ok(decoded_image) if decoded_image.size_bytes() >= self.decoded_bytes() => {
                self.replace(decoded_image)
            }
            Ok(_) | Err(_) => self.retry_at = Some(Instant::now() + RETRY_DELAY),
        }
    }

    pub(super) fn replace(&mut self, decoded_image: DecodedImage) {
        self.decoded_image = Some(decoded_image);
        self.retry_at = None;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui_kit::{Image, ImageFormat, RenderImage, SvgRenderer, TestAppContext};

    use super::CachedArtwork;
    use crate::artwork::cover_side::CoverSide;
    use crate::artwork::decode::DecodedImage;
    use crate::artwork::encode_rgba_png;

    fn make_image(renderer: &SvgRenderer, side: usize) -> Arc<RenderImage> {
        let png = encode_rgba_png(&[9; 4].repeat(side * side), side as u32, side as u32);
        let image = Image::from_bytes(ImageFormat::Png, png);
        image.to_image_data(renderer.clone()).unwrap()
    }

    #[gpui_kit::test]
    fn one_load_runs_at_a_time_and_takes_the_largest_side_asked_for(_: &mut TestAppContext) {
        let mut entry = CachedArtwork::default();
        assert!(entry.begin_load(CoverSide(64)));
        assert!(!entry.begin_load(CoverSide(192)));
        assert_eq!(entry.wanted_side(), CoverSide(192));

        entry.finish_load(Err("failed".into()));
        assert!(!entry.begin_load(CoverSide(64)), "a retry waits");
    }

    #[gpui_kit::test]
    fn a_fallback_smaller_than_the_shown_image_does_not_replace_it(cx: &mut TestAppContext) {
        let renderer = cx.update(|cx| cx.svg_renderer());
        let (shown_image, fallback) = (make_image(&renderer, 8), make_image(&renderer, 4));
        let mut entry = CachedArtwork::default();
        entry.finish_load(Ok(DecodedImage {
            image: shown_image.clone(),
            side: CoverSide(64),
        }));
        assert!(entry.begin_load(CoverSide(192)));

        entry.finish_load(Ok(DecodedImage::full(fallback.clone())));

        assert!(Arc::ptr_eq(entry.image().unwrap(), &shown_image));
        assert!(!entry.begin_load(CoverSide(192)), "a retry waits");
        entry.replace(DecodedImage::full(fallback.clone()));
        assert!(Arc::ptr_eq(entry.image().unwrap(), &fallback));
    }
}
