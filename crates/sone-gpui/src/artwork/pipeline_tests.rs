use std::sync::Arc;
use std::time::{Duration, Instant};

use fake_tidal::{make_image_bytes, FakeTidal};
use gpui_kit::{RenderImage, SharedString, TestAppContext};
use sone_core::now_secs;
use sone_core::sealed_file::hash_name;
use sone_store::OfflineCollection;

use super::cache::clear_images;
use super::cached_artwork::Artwork;
use super::cover_side::CoverSide;
use super::decode::decode_image;
use super::disk_cache::{FRESH_SECS, STALE_SECS};
use super::{to_tidal_image_url, ArtworkCache};
use crate::allocator::is_trim_pending;
use crate::backend::AppState;
use crate::collection::test_support::connect_library;

const WAIT_LIMIT: Duration = Duration::from_secs(10);
const URL: &str = "https://resources.tidal.com/images/aa/bb/320x320.jpg";
const PATH: &str = "/images/aa/bb/320x320.jpg";

fn read_status(cx: &mut TestAppContext, url: &str) -> Artwork {
    let url = SharedString::from(url.to_string());
    cx.update(|cx| ArtworkCache::lookup(&url, CoverSide::FULL, cx))
}

fn wait_until(cx: &mut TestAppContext, mut is_met: impl FnMut(&mut TestAppContext) -> bool) {
    let started_at = Instant::now();
    loop {
        cx.run_until_parked();
        if is_met(cx) {
            return;
        }
        assert!(
            started_at.elapsed() < WAIT_LIMIT,
            "the condition was never met"
        );
        std::thread::yield_now();
    }
}

pub(crate) fn wait_for_image(cx: &mut TestAppContext, url: &str) -> Arc<RenderImage> {
    let mut found = None;
    wait_until(cx, |cx| match read_status(cx, url) {
        Artwork::Ready(image) => {
            found = Some(image);
            true
        }
        _ => false,
    });
    found.unwrap()
}

fn read_pixels(image: &RenderImage) -> Vec<u8> {
    image.as_bytes(0).unwrap().to_vec()
}

fn decode_fake_image(cx: &mut TestAppContext, path: &str) -> Vec<u8> {
    let renderer = cx.update(|cx| cx.svg_renderer());
    read_pixels(&decode_image(make_image_bytes(path), renderer).unwrap())
}

fn forget_memory(cx: &mut TestAppContext) {
    cx.update(clear_images);
}

pub(crate) fn cut_connection(cx: &mut TestAppContext) {
    cx.update(|cx| AppState::global(cx).http.block("no route"));
}

fn age_cached_image(cx: &mut TestAppContext, url: &str, age_secs: u64) {
    cx.update(|cx| {
        let store = AppState::global(cx).collection.store().clone();
        let key = hash_name(&[url]);
        let entry = store.image_cache_entry(&key).unwrap().unwrap();
        let stored_at_secs = now_secs() - age_secs;
        store
            .put_image_cache_entry(&key, entry.size_bytes, stored_at_secs, u64::MAX / 2)
            .unwrap();
    });
}

fn read_stored_at_secs(cx: &mut TestAppContext, url: &str) -> u64 {
    cx.update(|cx| {
        let store = AppState::global(cx).collection.store().clone();
        store
            .image_cache_entry(&hash_name(&[url]))
            .unwrap()
            .unwrap()
            .stored_at_secs
    })
}

fn count_requests(server: &FakeTidal) -> usize {
    server.requests_to("GET", PATH).len()
}

#[gpui_kit::test]
fn an_image_is_fetched_once_and_then_comes_from_the_disk_after_the_memory_is_gone(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});

    let image = wait_for_image(cx, URL);
    assert_eq!(read_pixels(&image), decode_fake_image(cx, PATH));
    forget_memory(cx);
    let from_disk = wait_for_image(cx, URL);
    assert_eq!(count_requests(&server), 1);
    forget_memory(cx);
    cut_connection(cx);
    let again = wait_for_image(cx, URL);

    assert_eq!(read_pixels(&from_disk), read_pixels(&image));
    assert_eq!(read_pixels(&again), read_pixels(&image));
    assert_eq!(count_requests(&server), 1);
}

#[gpui_kit::test]
fn the_same_image_asked_for_twice_at_once_is_fetched_once(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let held_reply = server.hold_next("GET", PATH);

    assert!(matches!(read_status(cx, URL), Artwork::Pending));
    assert!(matches!(read_status(cx, URL), Artwork::Pending));
    wait_until(cx, |_| {
        server.held_count() == 0 && count_requests(&server) == 1
    });
    held_reply.release();

    wait_for_image(cx, URL);
    assert!(matches!(read_status(cx, URL), Artwork::Ready(_)));
    assert_eq!(count_requests(&server), 1);
}

#[gpui_kit::test]
fn a_loaded_image_asks_for_a_trim(cx: &mut TestAppContext) {
    let _server = connect_library(cx, |_| {});
    assert!(!cx.update(|cx| is_trim_pending(cx)));

    wait_for_image(cx, URL);

    assert!(cx.update(|cx| is_trim_pending(cx)));
}

#[gpui_kit::test]
fn a_stale_image_is_shown_at_once_and_refreshed_in_the_background(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    wait_for_image(cx, URL);
    age_cached_image(cx, URL, FRESH_SECS + 60);
    forget_memory(cx);
    let held_reply = server.hold_next("GET", PATH);

    wait_for_image(cx, URL);

    wait_until(cx, |_| {
        server.held_count() == 0 && count_requests(&server) == 2
    });
    assert!(read_stored_at_secs(cx, URL) + 60 < now_secs());
    held_reply.release();
    wait_until(cx, |cx| read_stored_at_secs(cx, URL) + 60 > now_secs());
}

#[gpui_kit::test]
fn a_failing_refresh_keeps_showing_the_stale_image(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    wait_for_image(cx, URL);
    age_cached_image(cx, URL, FRESH_SECS + 60);
    forget_memory(cx);
    cut_connection(cx);

    let image = wait_for_image(cx, URL);

    assert_eq!(read_pixels(&image), decode_fake_image(cx, PATH));
    assert_eq!(count_requests(&server), 1);
}

#[gpui_kit::test]
fn an_expired_image_is_refetched_and_still_shown_when_that_fails(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    wait_for_image(cx, URL);
    age_cached_image(cx, URL, STALE_SECS + 60);
    forget_memory(cx);
    cut_connection(cx);

    let image = wait_for_image(cx, URL);

    assert_eq!(read_pixels(&image), decode_fake_image(cx, PATH));
    assert_eq!(count_requests(&server), 1);
}

#[gpui_kit::test]
fn an_image_that_is_neither_cached_nor_reachable_is_unavailable(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    cut_connection(cx);

    wait_until(cx, |cx| {
        matches!(read_status(cx, URL), Artwork::Unavailable)
    });
}

#[gpui_kit::test]
fn a_damaged_cache_file_is_replaced_by_a_fresh_fetch(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    wait_for_image(cx, URL);
    cx.update(|cx| {
        let directory = AppState::global(cx)
            .settings_path
            .with_file_name("cache/covers");
        for entry in std::fs::read_dir(directory).unwrap() {
            std::fs::write(entry.unwrap().path(), "damaged").unwrap();
        }
    });
    forget_memory(cx);

    let image = wait_for_image(cx, URL);

    assert_eq!(read_pixels(&image), decode_fake_image(cx, PATH));
    assert_eq!(count_requests(&server), 2);
}

pub(crate) fn download_playlist(cx: &mut TestAppContext) -> FakeTidal {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[1, 2]);
    let playlist = OfflineCollection::Playlist("p".into());
    cx.update(|cx| {
        let state = AppState::global(cx);
        state.collection.enable_offline(&playlist).unwrap();
        let sync = state
            .collection
            .sync(sone_sync::SyncMode::Delta, sone_sync::SyncScope::All);
        state.block_on(sync).ok();
    });
    wait_until(cx, |cx| {
        cx.update(|cx| {
            let snapshot = AppState::global(cx).offline.snapshot().unwrap();
            let tracks_ready = (1..=2).all(|id| {
                let status = snapshot.tracks.get(&id);
                status.is_some_and(|status| status.state == sone_store::OfflineState::Ready)
            });
            tracks_ready
                && !snapshot
                    .tracks
                    .values()
                    .any(|status| status.is_cover_missing)
                && snapshot.collections_without_cover.is_empty()
        })
    });
    server
}

pub(crate) fn forget_images(cx: &mut TestAppContext) {
    forget_memory(cx);
    cx.update(|cx| {
        let state = AppState::global(cx);
        let directory = state.settings_path.with_file_name("cache");
        std::fs::remove_dir_all(directory).ok();
    });
}

#[gpui_kit::test]
fn the_covers_of_a_downloaded_playlist_resolve_without_a_connection_or_a_cache(
    cx: &mut TestAppContext,
) {
    let server = download_playlist(cx);
    let row_cover = to_tidal_image_url("cv-101", 160).unwrap();
    let player_bar_cover = to_tidal_image_url("cv-101", 160).unwrap();
    let header_cover = to_tidal_image_url("pl-p", 640).unwrap();
    let sidebar_cover = to_tidal_image_url("pl-p", 80).unwrap();
    cx.update(|cx| {
        let store = AppState::global(cx).collection.store().clone();
        assert!(store.image_cache_keys().unwrap().is_empty());
    });
    forget_images(cx);
    cut_connection(cx);
    let request_count = server.requests_to("GET", "/images/").len();

    for url in [&row_cover, &player_bar_cover, &header_cover, &sidebar_cover] {
        wait_for_image(cx, url);
    }

    assert_eq!(server.requests_to("GET", "/images/").len(), request_count);
    assert_eq!(
        read_pixels(&wait_for_image(cx, &header_cover)),
        decode_fake_image(cx, "/images/pl/p/640x640.jpg")
    );
}

#[gpui_kit::test]
fn a_size_that_is_not_downloaded_is_fetched_while_online_and_read_from_the_nearest_one_without_a_connection(
    cx: &mut TestAppContext,
) {
    let server = download_playlist(cx);
    let url = to_tidal_image_url("cv-101", 320).unwrap();
    forget_images(cx);

    let online_image = wait_for_image(cx, &url);

    assert_eq!(
        read_pixels(&online_image),
        decode_fake_image(cx, "/images/cv/101/320x320.jpg")
    );
    forget_images(cx);
    cut_connection(cx);
    let request_count = server.requests_to("GET", "/images/").len();

    let offline_image = wait_for_image(cx, &url);

    assert_eq!(
        read_pixels(&offline_image),
        decode_fake_image(cx, "/images/cv/101/640x640.jpg")
    );
    assert_eq!(server.requests_to("GET", "/images/").len(), request_count);
}

#[gpui_kit::test]
fn an_answer_that_is_not_an_image_is_neither_shown_nor_cached(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.fail_next(
        "GET",
        PATH,
        fake_tidal::Fault::Status(200, "<html>sign in</html>".into()),
    );

    wait_until(cx, |cx| {
        matches!(read_status(cx, URL), Artwork::Unavailable)
    });

    cx.update(|cx| {
        let store = AppState::global(cx).collection.store().clone();
        assert!(store.image_cache_keys().unwrap().is_empty());
    });
}

#[gpui_kit::test]
fn an_image_that_does_not_decode_leaves_the_disk(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let damaged_reply = fake_tidal::Fault::Status(200, "RIFF0000WEBPVP8 damaged".into());
    server.fail_next("GET", PATH, damaged_reply);

    wait_until(cx, |cx| {
        matches!(read_status(cx, URL), Artwork::Unavailable)
    });

    cx.update(|cx| {
        let store = AppState::global(cx).collection.store().clone();
        assert!(store.image_cache_keys().unwrap().is_empty());
    });
}
