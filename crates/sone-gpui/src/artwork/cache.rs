use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::*;

use super::loader::ImageLoader;
use crate::backend::AppState;

const RETRY_DELAY: Duration = Duration::from_secs(30);
const MAX_CACHE_BYTES: usize = 200 * 1024 * 1024;
const EVICTION_TARGET_PERCENT: usize = 90;

#[derive(Clone)]
pub(super) enum Artwork {
    Pending,
    Ready(Arc<Image>),
    Unavailable { retry_at: Instant },
}

struct CachedArtwork {
    artwork: Artwork,
    size_bytes: usize,
    last_used: u64,
}

pub struct ArtworkCache {
    entries: HashMap<SharedString, CachedArtwork>,
    total_bytes: usize,
    max_bytes: usize,
    use_counter: u64,
}

impl Default for ArtworkCache {
    fn default() -> Self {
        Self::with_limit(MAX_CACHE_BYTES)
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
        }
    }

    fn get(&mut self, url: &SharedString) -> Option<Artwork> {
        self.use_counter += 1;
        let slot = self.entries.get_mut(url)?;
        slot.last_used = self.use_counter;
        Some(slot.artwork.clone())
    }

    fn insert(&mut self, url: SharedString, artwork: Artwork, size_bytes: usize) {
        if let Some(previous) = self.entries.remove(&url) {
            self.total_bytes -= previous.size_bytes;
        }
        self.evict_to_fit(size_bytes);
        self.use_counter += 1;
        self.total_bytes += size_bytes;
        self.entries.insert(
            url,
            CachedArtwork {
                artwork,
                size_bytes,
                last_used: self.use_counter,
            },
        );
    }

    fn evict_to_fit(&mut self, incoming_bytes: usize) {
        if self.total_bytes + incoming_bytes <= self.max_bytes {
            return;
        }
        let target = self.max_bytes / 100 * EVICTION_TARGET_PERCENT;
        let mut by_age: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, slot)| slot.size_bytes > 0)
            .map(|(url, slot)| (slot.last_used, url.clone()))
            .collect();
        by_age.sort_unstable();
        for (_, url) in by_age {
            if self.total_bytes + incoming_bytes <= target {
                break;
            }
            if let Some(slot) = self.entries.remove(&url) {
                self.total_bytes -= slot.size_bytes;
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn has_ready(&self, url: &SharedString) -> bool {
        let slot = self.entries.get(url);
        slot.is_some_and(|slot| matches!(slot.artwork, Artwork::Ready(_)))
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub(super) fn lookup(url: &SharedString, cx: &mut App) -> Artwork {
        match cx.global_mut::<Self>().get(url) {
            Some(Artwork::Unavailable { retry_at }) if Instant::now() >= retry_at => {}
            Some(artwork) => return artwork,
            None => {}
        }
        cx.global_mut::<Self>()
            .insert(url.clone(), Artwork::Pending, 0);
        let state = AppState::global(cx);
        let loader = ImageLoader {
            offline: state.offline.clone(),
            disk_cache: state.image_cache.clone(),
            http: state.http.clone(),
        };
        let load_url = url.to_string();
        let load_loader = loader.clone();
        let loaded = state.spawn(async move { load_loader.load(&load_url).await });
        let url = url.clone();
        cx.spawn(async move |cx| {
            let loaded = loaded.await.and_then(|result| result);
            let is_stale = loaded.as_ref().is_ok_and(|loaded| loaded.is_stale);
            let (artwork, size_bytes) = match loaded {
                Ok(loaded) => make_ready(loaded.bytes),
                Err(message) => {
                    log::warn!("[artwork] {url}: {message}");
                    let retry_at = Instant::now() + RETRY_DELAY;
                    (Artwork::Unavailable { retry_at }, 0)
                }
            };
            let refresh = cx.update(|cx| {
                cx.global_mut::<Self>()
                    .insert(url.clone(), artwork, size_bytes);
                cx.refresh_windows();
                let refresh_url = url.to_string();
                is_stale.then(|| {
                    AppState::global(cx).spawn(async move { loader.refresh(&refresh_url).await })
                })
            });
            let Some(refresh) = refresh else {
                return;
            };
            match refresh.await.and_then(|result| result) {
                Ok(bytes) => {
                    let (artwork, size_bytes) = make_ready(bytes);
                    cx.update(|cx| {
                        cx.global_mut::<Self>().insert(url, artwork, size_bytes);
                        cx.refresh_windows();
                    });
                }
                Err(message) => log::warn!("[artwork] {url} was not refreshed: {message}"),
            }
        })
        .detach();
        Artwork::Pending
    }
}

fn make_ready(bytes: Vec<u8>) -> (Artwork, usize) {
    let size_bytes = bytes.len();
    let image = Image::from_bytes(detect_image_format(&bytes), bytes);
    (Artwork::Ready(Arc::new(image)), size_bytes)
}

pub(super) fn detect_image_format(bytes: &[u8]) -> ImageFormat {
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
    use super::{detect_image_format, Artwork, ArtworkCache};
    use gpui_kit::{ImageFormat, SharedString};

    fn fill(cache: &mut ArtworkCache, name: &str, size_bytes: usize) {
        cache.insert(
            SharedString::from(name.to_string()),
            Artwork::Pending,
            size_bytes,
        );
    }

    #[test]
    fn the_cache_drops_the_least_recently_used_covers_past_its_limit() {
        let mut cache = ArtworkCache::with_limit(1000);
        fill(&mut cache, "a", 400);
        fill(&mut cache, "b", 400);
        cache.get(&"a".into());
        fill(&mut cache, "c", 400);
        assert!(cache.get(&"b".into()).is_none(), "b was the oldest cover");
        assert!(cache.get(&"a".into()).is_some());
        assert!(cache.get(&"c".into()).is_some());
        assert!(cache.total_bytes() <= 1000);
    }

    #[test]
    fn eviction_leaves_headroom_below_the_limit() {
        let mut cache = ArtworkCache::with_limit(1000);
        for index in 0..10 {
            fill(&mut cache, &format!("cover-{index}"), 100);
        }
        fill(&mut cache, "next", 100);
        assert!(cache.total_bytes() <= 900, "{}", cache.total_bytes());
        assert!(cache.get(&"next".into()).is_some());
    }

    #[test]
    fn replacing_a_cover_does_not_double_count_its_size() {
        let mut cache = ArtworkCache::with_limit(1000);
        fill(&mut cache, "a", 300);
        fill(&mut cache, "a", 500);
        assert_eq!(cache.total_bytes(), 500);
        assert_eq!(cache.len(), 1);
    }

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
