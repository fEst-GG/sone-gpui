use gpui_kit::*;
use sone_sync::SyncTrigger;

use crate::artwork::ArtworkCache;
use crate::backend::AppState;
use crate::collection::Library;
use crate::lyrics::LyricsCache;
use crate::pages::reset_caches;
use crate::settings_sheet::SettingsHost;

pub fn refresh_app(cx: &mut App) {
    let images = AppState::global(cx).image_cache.clone();
    cx.spawn(async move |cx| {
        let clear_result = cx
            .background_executor()
            .spawn(async move { images.clear() })
            .await;
        if let Err(error) = clear_result {
            log::warn!("[refresh] the image cache was not cleared: {error}");
        }
        cx.update(|cx| {
            cx.set_global(ArtworkCache::default());
            cx.set_global(LyricsCache::default());
            reset_caches(cx);
            Library::request_sync(SyncTrigger::Manual, cx);
            SettingsHost::global(cx).update(cx, |host, cx| host.request_refresh(cx));
        });
    })
    .detach();
}
