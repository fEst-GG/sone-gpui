use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::*;

use super::cached_artwork::{Artwork, CachedArtwork};
use super::cover_side::CoverSide;
use super::decode::DecodedImage;
use super::frame_usage::{FrameUsage, WindowUsage};

const MAX_DECODED_BYTES: usize = 32 * 1024 * 1024;

pub struct ArtworkCache {
    entries: HashMap<SharedString, CachedArtwork>,
    total_bytes: usize,
    max_bytes: usize,
    use_counter: u64,
    window_usage: WindowUsage,
    painted_images: HashMap<ImageId, Arc<RenderImage>>,
}

impl Default for ArtworkCache {
    fn default() -> Self {
        Self::with_limit(MAX_DECODED_BYTES)
    }
}

impl Global for ArtworkCache {}

impl ArtworkCache {
    pub fn with_limit(max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            total_bytes: 0,
            max_bytes,
            use_counter: 0,
            window_usage: WindowUsage::default(),
            painted_images: HashMap::new(),
        }
    }

    pub(super) fn entry(&mut self, key: &SharedString) -> &mut CachedArtwork {
        self.use_counter += 1;
        let entry = self.entries.entry(key.clone()).or_default();
        entry.last_used = self.use_counter;
        entry
    }

    pub(super) fn peek(&self, key: &SharedString) -> Option<Artwork> {
        self.entries.get(key).map(CachedArtwork::artwork)
    }

    pub(super) fn wanted_side(&self, key: &SharedString) -> CoverSide {
        self.entries
            .get(key)
            .map_or(CoverSide::FULL, CachedArtwork::wanted_side)
    }

    pub(super) fn is_loading(&self, key: &SharedString) -> bool {
        self.entries.get(key).is_some_and(|entry| entry.is_loading)
    }

    pub(super) fn finish_load(
        &mut self,
        key: &SharedString,
        result: Result<DecodedImage, String>,
    ) -> bool {
        let Some(entry) = self.entries.get_mut(key) else {
            return false;
        };
        self.total_bytes -= entry.decoded_bytes();
        entry.finish_load(result);
        self.total_bytes += entry.decoded_bytes();
        true
    }

    pub(super) fn refresh(&mut self, key: &SharedString, image: DecodedImage) -> bool {
        let Some(entry) = self.entries.get_mut(key) else {
            return false;
        };
        self.total_bytes -= entry.decoded_bytes();
        entry.replace(image);
        self.total_bytes += entry.decoded_bytes();
        true
    }

    fn evict_to_fit(&mut self, usage: &FrameUsage) {
        if self.total_bytes <= self.max_bytes {
            return;
        }
        let mut by_age: Vec<_> = self
            .entries
            .iter()
            .filter(|(key, entry)| {
                let image = entry.image();
                image.is_some_and(|image| !usage.contains(key, image.id))
            })
            .map(|(key, entry)| (entry.last_used, key.clone()))
            .collect();
        by_age.sort_unstable();
        for (_, key) in by_age {
            if self.total_bytes <= self.max_bytes {
                break;
            }
            if let Some(entry) = self.entries.remove(&key) {
                self.total_bytes -= entry.decoded_bytes();
            }
        }
    }

    fn take_released(&mut self, usage: &FrameUsage) -> Vec<Arc<RenderImage>> {
        let cached_ids: HashSet<_> = self
            .entries
            .values()
            .filter_map(|entry| entry.image().map(|image| image.id))
            .collect();
        self.painted_images
            .extract_if(|id, _| !cached_ids.contains(id) && !usage.images.contains(id))
            .map(|(_, image)| image)
            .collect()
    }

    fn finish_frame(window_id: WindowId, cx: &mut App) {
        let open_windows = cx.windows().iter().map(|w| w.window_id()).collect();
        let cache = cx.global_mut::<Self>();
        let usage = cache.window_usage.finish_frame(window_id, &open_windows);
        cache.evict_to_fit(&usage);
        for image in cache.take_released(&usage) {
            cx.drop_image(image, None);
        }
    }

    pub(super) fn mark_key(key: &SharedString, window: &Window, cx: &mut App) {
        let usage = Self::begin_usage(window, cx);
        usage.keys.insert(key.clone());
    }

    pub(super) fn mark_painted(image: &Arc<RenderImage>, window: &Window, cx: &mut App) {
        let usage = Self::begin_usage(window, cx);
        usage.images.insert(image.id);
        let cache = cx.global_mut::<Self>();
        cache.painted_images.insert(image.id, image.clone());
    }

    pub fn begin_frame(window: &Window, cx: &mut App) {
        Self::begin_usage(window, cx);
    }

    fn begin_usage<'a>(window: &Window, cx: &'a mut App) -> &'a mut FrameUsage {
        let window_id = window.window_handle().window_id();
        if !cx
            .default_global::<Self>()
            .window_usage
            .is_drawing(window_id)
        {
            cx.defer(move |cx| Self::finish_frame(window_id, cx));
        }
        cx.global_mut::<Self>().window_usage.drawing_mut(window_id)
    }

    #[cfg(test)]
    pub(crate) fn has_ready(&self, key: &SharedString) -> bool {
        matches!(self.peek(key), Some(Artwork::Ready(_)))
    }

    #[cfg(test)]
    pub(super) fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    #[cfg(test)]
    pub(super) fn painted_count(&self) -> usize {
        self.painted_images.len()
    }
}

pub fn clear_images(cx: &mut App) {
    cx.defer(|cx| {
        let previous = std::mem::take(cx.global_mut::<ArtworkCache>());
        for image in previous.painted_images.into_values() {
            cx.drop_image(image, None);
        }
        cx.refresh_windows();
    });
}
