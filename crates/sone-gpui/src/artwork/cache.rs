use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::*;

use super::cached_artwork::{Artwork, CachedArtwork};
use super::cover_side::CoverSide;
use super::decode::DecodedImage;
use super::usage::{ShownKeys, UsageRegistry, UsageToken};

const MAX_DECODED_BYTES: usize = 32 * 1024 * 1024;

pub struct ArtworkCache {
    entries: HashMap<SharedString, CachedArtwork>,
    total_bytes: usize,
    max_bytes: usize,
    use_counter: u64,
    shown_keys: ShownKeys,
    shown_images: UsageRegistry<ImageId>,
    is_eviction_pending: bool,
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
            shown_keys: ShownKeys::default(),
            shown_images: UsageRegistry::default(),
            is_eviction_pending: false,
            painted_images: HashMap::new(),
        }
    }

    pub(super) fn entry(&mut self, key: &SharedString) -> &mut CachedArtwork {
        self.use_counter += 1;
        let entry = self.entries.entry(key.clone()).or_default();
        entry.last_used = self.use_counter;
        entry
    }

    fn touch(&mut self, key: &SharedString) {
        self.use_counter += 1;
        if let Some(entry) = self.entries.get_mut(key) {
            entry.last_used = self.use_counter;
        }
    }

    pub(super) fn peek(&self, key: &SharedString) -> Option<Artwork> {
        self.entries.get(key).map(CachedArtwork::artwork)
    }

    pub(super) fn wanted_side(&self, key: &SharedString) -> CoverSide {
        self.entries
            .get(key)
            .map_or(CoverSide::FULL, CachedArtwork::wanted_side)
    }

    pub(super) fn awaits_retry(&self, key: &SharedString) -> bool {
        self.entries
            .get(key)
            .is_some_and(CachedArtwork::awaits_retry)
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

    fn evict_to_fit(&mut self) {
        if self.total_bytes <= self.max_bytes {
            return;
        }
        let mut by_age: Vec<_> = self
            .entries
            .iter()
            .filter(|(key, entry)| {
                let image = entry.image();
                image.is_some_and(|image| {
                    !self.shown_keys.contains(key) && !self.shown_images.contains(&image.id)
                })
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

    fn take_released_images(&mut self) -> Vec<Arc<RenderImage>> {
        let cached_ids: HashSet<_> = self
            .entries
            .values()
            .filter_map(|entry| entry.image().map(|image| image.id))
            .collect();
        let shown_images = &self.shown_images;
        self.painted_images
            .extract_if(|id, _| !cached_ids.contains(id) && !shown_images.contains(id))
            .map(|(_, image)| image)
            .collect()
    }

    fn evict(cx: &mut App) {
        let cache = cx.global_mut::<Self>();
        cache.is_eviction_pending = false;
        cache.shown_images.take_released();
        for key in cache.shown_keys.take_released() {
            cache.touch(&key);
        }
        cache.evict_to_fit();
        for image in cache.take_released_images() {
            cx.drop_image(image, None);
        }
    }

    pub(super) fn mark_key(key: &SharedString, window: &mut Window, cx: &mut App) {
        Self::schedule_eviction(cx);
        let cache = cx.global_mut::<Self>();
        let view_id = window.current_view();
        hold_token(key.clone().into(), window, || {
            cache.shown_keys.acquire(key, view_id)
        });
    }

    pub(super) fn mark_painted(image: &Arc<RenderImage>, window: &mut Window, cx: &mut App) {
        Self::schedule_eviction(cx);
        let cache = cx.global_mut::<Self>();
        cache.painted_images.insert(image.id, image.clone());
        hold_token(
            ElementId::named_usize("artwork", image.id.0),
            window,
            || cache.shown_images.acquire(image.id),
        );
    }

    pub(super) fn notify_views(key: &SharedString, cx: &mut App) {
        Self::schedule_eviction(cx);
        for view_id in cx.global::<Self>().shown_keys.view_ids(key) {
            cx.notify(view_id);
        }
    }

    pub fn schedule_eviction(cx: &mut App) {
        let cache = cx.default_global::<Self>();
        if !std::mem::replace(&mut cache.is_eviction_pending, true) {
            cx.defer(Self::evict);
        }
    }

    #[cfg(test)]
    pub(crate) fn has_ready(&self, key: &SharedString) -> bool {
        matches!(self.peek(key), Some(Artwork::Ready(_)))
    }

    #[cfg(test)]
    pub(crate) fn has_pending_loads(&self) -> bool {
        self.entries.values().any(|entry| entry.is_loading)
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

fn hold_token(id: ElementId, window: &mut Window, acquire: impl FnOnce() -> UsageToken) {
    window.with_global_id(id, |id, window| {
        window.with_element_state(id, |token: Option<UsageToken>, _| {
            ((), token.unwrap_or_else(acquire))
        })
    })
}

pub fn clear_images(cx: &mut App) {
    cx.defer(|cx| {
        let cache = cx.global_mut::<ArtworkCache>();
        let previous = std::mem::take(cache);
        cache.shown_keys = previous.shown_keys;
        cache.shown_images = previous.shown_images;
        for image in previous.painted_images.into_values() {
            cx.drop_image(image, None);
        }
        cx.refresh_windows();
    });
}
