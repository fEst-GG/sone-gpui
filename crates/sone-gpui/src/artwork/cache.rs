use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::*;

use super::decode::count_decoded_bytes;
use super::frame_usage::{FrameUsage, WindowUsage};
use super::loader::ImageLoader;
use crate::backend::AppState;

pub(super) const RETRY_DELAY: Duration = Duration::from_secs(30);
const MAX_DECODED_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone)]
pub(super) enum Artwork {
    Pending,
    Ready(Arc<RenderImage>),
    Unavailable { retry_at: Instant },
}

impl Artwork {
    pub(super) fn unavailable() -> Self {
        Self::Unavailable {
            retry_at: Instant::now() + RETRY_DELAY,
        }
    }

    fn decoded_bytes(&self) -> usize {
        match self {
            Self::Ready(image) => count_decoded_bytes(image),
            Self::Pending | Self::Unavailable { .. } => 0,
        }
    }
}

struct CachedArtwork {
    artwork: Artwork,
    decoded_bytes: usize,
    last_used: u64,
}

impl CachedArtwork {
    fn image(&self) -> Option<&Arc<RenderImage>> {
        match &self.artwork {
            Artwork::Ready(image) => Some(image),
            Artwork::Pending | Artwork::Unavailable { .. } => None,
        }
    }
}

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

    pub(super) fn get(&mut self, key: &SharedString) -> Option<Artwork> {
        self.use_counter += 1;
        let slot = self.entries.get_mut(key)?;
        slot.last_used = self.use_counter;
        Some(slot.artwork.clone())
    }

    pub(super) fn peek(&self, key: &SharedString) -> Option<&Artwork> {
        self.entries.get(key).map(|slot| &slot.artwork)
    }

    pub(super) fn insert(&mut self, key: SharedString, artwork: Artwork) {
        self.use_counter += 1;
        let decoded_bytes = artwork.decoded_bytes();
        let slot = CachedArtwork {
            artwork,
            decoded_bytes,
            last_used: self.use_counter,
        };
        if let Some(previous) = self.entries.insert(key, slot) {
            self.total_bytes -= previous.decoded_bytes;
        }
        self.total_bytes += decoded_bytes;
    }

    pub(super) fn replace(&mut self, key: SharedString, artwork: Artwork) -> bool {
        let is_cached = self.entries.contains_key(&key);
        if is_cached {
            self.insert(key, artwork);
        }
        is_cached
    }

    fn evict_to_fit(&mut self, usage: &FrameUsage) {
        if self.total_bytes <= self.max_bytes {
            return;
        }
        let mut by_age: Vec<_> = self
            .entries
            .iter()
            .filter(|(key, slot)| {
                let image = slot.image();
                image.is_some_and(|image| !usage.contains(key, image.id))
            })
            .map(|(key, slot)| (slot.last_used, key.clone()))
            .collect();
        by_age.sort_unstable();
        for (_, key) in by_age {
            if self.total_bytes <= self.max_bytes {
                break;
            }
            if let Some(slot) = self.entries.remove(&key) {
                self.total_bytes -= slot.decoded_bytes;
            }
        }
    }

    fn take_released(&mut self, usage: &FrameUsage) -> Vec<Arc<RenderImage>> {
        let cached_ids: HashSet<_> = self
            .entries
            .values()
            .filter_map(|slot| slot.image().map(|image| image.id))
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

    pub(super) fn use_in_frame(key: &SharedString, window: &Window, cx: &mut App) -> Artwork {
        Self::mark_key(key, window, cx);
        Self::lookup(key, cx)
    }

    pub(super) fn lookup(url: &SharedString, cx: &mut App) -> Artwork {
        match cx.global_mut::<Self>().get(url) {
            Some(Artwork::Unavailable { retry_at }) if Instant::now() >= retry_at => {}
            Some(artwork) => return artwork,
            None => {}
        }
        cx.global_mut::<Self>()
            .insert(url.clone(), Artwork::Pending);
        let state = AppState::global(cx);
        let loader = ImageLoader {
            offline: state.offline.clone(),
            disk_cache: state.image_cache.clone(),
            http: state.http.clone(),
        };
        let load_url = url.to_string();
        let load_loader = loader.clone();
        let load_result = state.spawn(async move { load_loader.load(&load_url).await });
        let renderer = cx.svg_renderer();
        let url = url.clone();
        cx.spawn(async move |cx| {
            let load_result = load_result.await.and_then(|result| result);
            let is_stale = load_result
                .as_ref()
                .is_ok_and(|loaded_image| loaded_image.is_stale);
            let decode_result = match load_result {
                Ok(loaded_image) => {
                    let (loader, url, renderer) = (loader.clone(), url.clone(), renderer.clone());
                    let decode = async move { loader.decode(&url, loaded_image.bytes, renderer) };
                    cx.background_spawn(decode).await
                }
                Err(message) => Err(message),
            };
            let artwork = decode_result.map_or_else(
                |message| {
                    log::warn!("[artwork] {url}: {message}");
                    Artwork::unavailable()
                },
                Artwork::Ready,
            );
            let refresh = cx.update(|cx| {
                if !cx.global_mut::<Self>().replace(url.clone(), artwork) {
                    return None;
                }
                cx.refresh_windows();
                let loader = loader.clone();
                let refresh_url = url.to_string();
                is_stale.then(|| {
                    AppState::global(cx).spawn(async move { loader.refresh(&refresh_url).await })
                })
            });
            let Some(refresh) = refresh else {
                return;
            };
            let refresh_result = match refresh.await.and_then(|result| result) {
                Ok(bytes) => {
                    let url = url.clone();
                    let decode = async move { loader.decode(&url, bytes, renderer) };
                    cx.background_spawn(decode).await
                }
                Err(message) => Err(message),
            };
            match refresh_result {
                Ok(image) => cx.update(|cx| {
                    if cx.global_mut::<Self>().replace(url, Artwork::Ready(image)) {
                        cx.refresh_windows();
                    }
                }),
                Err(message) => log::warn!("[artwork] {url} was not refreshed: {message}"),
            }
        })
        .detach();
        Artwork::Pending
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
