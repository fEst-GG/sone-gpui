use std::sync::Arc;

use gpui_kit::*;

use super::cache::ArtworkCache;
use super::cached_artwork::{Artwork, RETRY_DELAY};
use super::cover_side::CoverSide;
use super::decode::DecodedImage;
use super::loader::ImageLoader;
use crate::allocator;
use crate::backend::AppState;

impl ArtworkCache {
    pub(super) fn use_in_frame(
        key: &SharedString,
        side: CoverSide,
        window: &mut Window,
        cx: &mut App,
    ) -> Artwork {
        Self::mark_key(key, window, cx);
        Self::lookup(key, side, cx)
    }

    pub(super) fn lookup(url: &SharedString, side: CoverSide, cx: &mut App) -> Artwork {
        let entry = cx.global_mut::<Self>().entry(url);
        let has_begun = entry.begin_load(side);
        let artwork = entry.artwork();
        if has_begun {
            Self::load(url.clone(), cx);
        }
        artwork
    }

    fn schedule_retry(key: &SharedString, cx: &mut App) {
        if !cx.global::<Self>().awaits_retry(key) {
            return;
        }
        let key = key.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(RETRY_DELAY).await;
            cx.update(|cx| {
                if cx.global::<Self>().is_shown(&key) {
                    cx.refresh_windows();
                }
            });
        })
        .detach();
    }

    fn load(url: SharedString, cx: &mut App) {
        let state = AppState::global(cx);
        let loader = Arc::new(ImageLoader {
            offline: state.offline.clone(),
            disk_cache: state.image_cache.clone(),
            http: state.http.clone(),
        });
        let load_loader = loader.clone();
        let load_url = url.clone();
        let load_result = state.spawn(async move { load_loader.load(&load_url).await });
        cx.spawn(async move |cx| {
            let load_result = load_result.await.and_then(|result| result);
            let is_stale = load_result
                .as_ref()
                .is_ok_and(|loaded_image| loaded_image.is_stale);
            let decode_result = match load_result {
                Ok(loaded_image) => decode(&loader, &url, loaded_image.bytes, cx).await,
                Err(message) => Err(message),
            };
            if let Err(message) = &decode_result {
                log::warn!("[artwork] {url}: {message}");
            }
            let is_shown = cx.update(|cx| {
                let is_shown = cx.global_mut::<Self>().finish_load(&url, decode_result);
                cx.refresh_windows();
                allocator::trim_soon(cx);
                Self::schedule_retry(&url, cx);
                is_shown
            });
            if !is_shown || !is_stale {
                return;
            }
            let refresh = cx.update(|cx| {
                let (loader, url) = (loader.clone(), url.clone());
                AppState::global(cx).spawn(async move { loader.refresh(&url).await })
            });
            let refresh_result = match refresh.await.and_then(|result| result) {
                Ok(bytes) => decode(&loader, &url, bytes, cx).await,
                Err(message) => Err(message),
            };
            match refresh_result {
                Ok(image) => cx.update(|cx| {
                    if cx.global_mut::<Self>().refresh(&url, image) {
                        cx.refresh_windows();
                    }
                }),
                Err(message) => log::warn!("[artwork] {url} was not refreshed: {message}"),
            }
        })
        .detach();
    }
}

async fn decode(
    loader: &Arc<ImageLoader>,
    url: &SharedString,
    bytes: Vec<u8>,
    cx: &AsyncApp,
) -> Result<DecodedImage, String> {
    let (renderer, side) = cx.update(|cx| {
        let side = cx.global::<ArtworkCache>().wanted_side(url);
        (cx.svg_renderer(), side)
    });
    let (loader, url) = (loader.clone(), url.clone());
    cx.background_spawn(async move { loader.decode(&url, bytes, side, renderer) })
        .await
}
