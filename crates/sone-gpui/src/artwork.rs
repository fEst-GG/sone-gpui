use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::backend::AppState;

const RETRY_DELAY: Duration = Duration::from_secs(30);
const MAX_CACHE_BYTES: usize = 200 * 1024 * 1024;
const EVICTION_TARGET_PERCENT: usize = 90;

#[derive(Clone)]
enum Artwork {
    Pending,
    Ready(Arc<Image>),
    Unavailable { retry_at: Instant },
}

struct Slot {
    artwork: Artwork,
    size_bytes: usize,
    last_used: u64,
}

pub struct ArtworkCache {
    entries: HashMap<SharedString, Slot>,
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
        self.evict_for(size_bytes);
        self.use_counter += 1;
        self.total_bytes += size_bytes;
        self.entries.insert(
            url,
            Slot {
                artwork,
                size_bytes,
                last_used: self.use_counter,
            },
        );
    }

    fn evict_for(&mut self, incoming_bytes: usize) {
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
    fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    fn lookup(url: &SharedString, cx: &mut App) -> Artwork {
        match cx.global_mut::<Self>().get(url) {
            Some(Artwork::Unavailable { retry_at }) if Instant::now() >= retry_at => {}
            Some(artwork) => return artwork,
            None => {}
        }
        cx.global_mut::<Self>()
            .insert(url.clone(), Artwork::Pending, 0);
        let state = AppState::global(cx);
        let http = state.http.clone();
        let request_url = url.to_string();
        let bytes = state.spawn(async move {
            let client = http.client().map_err(|e| e.cause)?;
            let response = client
                .get(&request_url)
                .send()
                .await
                .and_then(|response| response.error_for_status())
                .map_err(|e| e.to_string())?;
            let bytes = response.bytes().await.map_err(|e| e.to_string())?;
            Ok::<_, String>(bytes.to_vec())
        });
        let url = url.clone();
        cx.spawn(async move |cx| {
            let (artwork, size_bytes) = match bytes.await.and_then(|result| result) {
                Ok(bytes) => {
                    let size_bytes = bytes.len();
                    let image = Image::from_bytes(detect_image_format(&bytes), bytes);
                    (Artwork::Ready(Arc::new(image)), size_bytes)
                }
                Err(message) => {
                    log::warn!("[artwork] {url}: {message}");
                    let retry_at = Instant::now() + RETRY_DELAY;
                    (Artwork::Unavailable { retry_at }, 0)
                }
            };
            cx.update(|cx| {
                cx.global_mut::<Self>().insert(url, artwork, size_bytes);
                cx.refresh_windows();
            });
        })
        .detach();
        Artwork::Pending
    }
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

pub fn to_tidal_image_url(id: &str, size: u32) -> Option<SharedString> {
    if id.is_empty() {
        return None;
    }
    if id.starts_with("http") {
        return Some(id.to_string().into());
    }
    let snapped_size = match size {
        0..=160 => 160,
        161..=320 => 320,
        321..=640 => 640,
        _ => 1280,
    };
    let path = id.replace('-', "/");
    Some(
        format!("https://resources.tidal.com/images/{path}/{snapped_size}x{snapped_size}.jpg")
            .into(),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Album,
    Playlist,
}

#[derive(IntoElement)]
pub struct TidalImage {
    url: Option<SharedString>,
    kind: ImageKind,
}

impl TidalImage {
    pub fn new(url: Option<SharedString>, kind: ImageKind) -> Self {
        Self { url, kind }
    }
}

impl RenderOnce for TidalImage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let artwork = match &self.url {
            Some(url) => ArtworkCache::lookup(url, cx),
            None => Artwork::Unavailable {
                retry_at: Instant::now(),
            },
        };
        let frame = div().size_full().overflow_hidden();
        match artwork {
            Artwork::Ready(image) => {
                frame.child(img(image).size_full().object_fit(ObjectFit::Cover))
            }
            Artwork::Pending => frame.bg(theme.bg_surface_hover),
            Artwork::Unavailable { .. } => {
                let icon = match self.kind {
                    ImageKind::Album => "icons/list-music.svg",
                    ImageKind::Playlist => "icons/play.svg",
                };
                frame
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(theme.bg_button, 0.),
                        linear_color_stop(theme.bg_surface, 1.),
                    ))
                    .child(svg().path(icon).size(px(24.)).text_color(rgb(GRAY_600)))
            }
        }
    }
}

const GRAY_600: u32 = 0x4a5565;

#[cfg(test)]
mod tests {
    use super::{detect_image_format, to_tidal_image_url, Artwork, ArtworkCache};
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
    fn cover_ids_become_resource_urls_at_the_nearest_size() {
        assert_eq!(
            to_tidal_image_url("ab-cd-ef", 80).unwrap().as_ref(),
            "https://resources.tidal.com/images/ab/cd/ef/160x160.jpg"
        );
        assert_eq!(
            to_tidal_image_url("ab-cd", 161).unwrap().as_ref(),
            "https://resources.tidal.com/images/ab/cd/320x320.jpg"
        );
        assert_eq!(
            to_tidal_image_url("ab", 641).unwrap().as_ref(),
            "https://resources.tidal.com/images/ab/1280x1280.jpg"
        );
    }

    #[test]
    fn full_urls_pass_through_and_empty_ids_have_no_url() {
        assert_eq!(
            to_tidal_image_url("https://example.com/a.jpg", 160)
                .unwrap()
                .as_ref(),
            "https://example.com/a.jpg"
        );
        assert!(to_tidal_image_url("", 160).is_none());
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
