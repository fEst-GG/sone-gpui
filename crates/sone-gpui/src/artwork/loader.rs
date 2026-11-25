use std::sync::Arc;

use gpui_kit::SvgRenderer;
use sone_core::now_secs;
use sone_net::proxy_http::ProxiedHttp;
use sone_offline::{parse_cover_url, OfflineLibrary, IMAGE_BASE_URL};

use super::cover_side::CoverSide;
use super::decode::{decode_cover, DecodedImage};
use super::disk_cache::{CachedImage, Freshness, ImageDiskCache};

const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

pub(super) struct LoadedImage {
    pub(super) bytes: Vec<u8>,
    pub(super) is_stale: bool,
}

pub(super) struct ImageLoader {
    pub(super) offline: OfflineLibrary,
    pub(super) disk_cache: Arc<ImageDiskCache>,
    pub(super) http: ProxiedHttp,
}

impl ImageLoader {
    pub(super) async fn load(&self, url: &str) -> Result<LoadedImage, String> {
        if let Some(bytes) = self.read_offline_cover(url).await {
            return Ok(LoadedImage {
                bytes,
                is_stale: false,
            });
        }
        let cached = self.read_disk_cache(url).await;
        match cached {
            Some(CachedImage {
                bytes,
                freshness: Freshness::Fresh,
            }) => Ok(LoadedImage {
                bytes,
                is_stale: false,
            }),
            Some(CachedImage {
                bytes,
                freshness: Freshness::Stale,
            }) => Ok(LoadedImage {
                bytes,
                is_stale: true,
            }),
            expired => match (self.refresh(url).await, expired) {
                (Ok(bytes), _) => Ok(LoadedImage {
                    bytes,
                    is_stale: false,
                }),
                (Err(message), Some(expired)) => {
                    log::warn!("[artwork] {url}: {message}; the expired copy is shown");
                    Ok(LoadedImage {
                        bytes: expired.bytes,
                        is_stale: false,
                    })
                }
                (Err(message), None) => match self.read_nearest_offline_cover(url).await {
                    Some(bytes) => Ok(LoadedImage {
                        bytes,
                        is_stale: false,
                    }),
                    None => Err(message),
                },
            },
        }
    }

    pub(super) async fn refresh(&self, url: &str) -> Result<Vec<u8>, String> {
        let bytes = self.fetch(url).await?;
        let disk_cache = self.disk_cache.clone();
        let stored_url = url.to_string();
        let stored_bytes = bytes.clone();
        let write = tokio::task::spawn_blocking(move || {
            disk_cache.write(&stored_url, &stored_bytes, now_secs())
        });
        if let Ok(Err(error)) = write.await {
            log::warn!("[artwork] {url} was not cached: {error}");
        }
        Ok(bytes)
    }

    pub(super) fn decode(
        &self,
        url: &str,
        bytes: Vec<u8>,
        side: CoverSide,
        renderer: SvgRenderer,
    ) -> Result<DecodedImage, String> {
        decode_cover(bytes, side, renderer).inspect_err(|_| self.disk_cache.remove(url))
    }

    async fn read_offline_cover(&self, url: &str) -> Option<Vec<u8>> {
        let key = parse_cover_url(IMAGE_BASE_URL, url)?;
        let offline = self.offline.clone();
        let read = tokio::task::spawn_blocking(move || offline.read_cover(&key));
        read.await.ok().flatten()
    }

    async fn read_nearest_offline_cover(&self, url: &str) -> Option<Vec<u8>> {
        let key = parse_cover_url(IMAGE_BASE_URL, url)?;
        let offline = self.offline.clone();
        let read = tokio::task::spawn_blocking(move || offline.read_nearest_cover(&key));
        read.await.ok().flatten()
    }

    async fn read_disk_cache(&self, url: &str) -> Option<CachedImage> {
        let disk_cache = self.disk_cache.clone();
        let url = url.to_string();
        let read = tokio::task::spawn_blocking(move || disk_cache.read(&url, now_secs()));
        read.await.ok().flatten()
    }

    async fn fetch(&self, url: &str) -> Result<Vec<u8>, String> {
        let request_url = match url.strip_prefix(IMAGE_BASE_URL) {
            Some(path) => format!("{}{path}", self.offline.image_base_url()),
            None => url.to_string(),
        };
        let client = self.http.client().map_err(|e| e.cause)?;
        let response = client
            .get(&request_url)
            .send()
            .await
            .and_then(|response| response.error_for_status())
            .map_err(|e| e.without_url().to_string())?;
        let bytes = response
            .bytes()
            .await
            .map_err(|e| e.without_url().to_string())?;
        match is_image(&bytes) && bytes.len() <= MAX_IMAGE_BYTES {
            true => Ok(bytes.to_vec()),
            false => Err("the server did not send a usable image".into()),
        }
    }
}

fn is_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(&[0xff, 0xd8, 0xff])
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}
