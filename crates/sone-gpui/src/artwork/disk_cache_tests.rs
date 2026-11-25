use std::fs;
use std::sync::Arc;

use sone_core::crypto::Crypto;
use sone_store::LibraryStore;

use super::disk_cache::{Freshness, ImageDiskCache, FRESH_SECS, STALE_SECS};

const URL: &str = "https://resources.tidal.com/images/ab/cd/320x320.jpg";
const NOW_SECS: u64 = 10_000_000;

struct Fixture {
    cache: ImageDiskCache,
    store: Arc<LibraryStore>,
    crypto: Arc<Crypto>,
    directory: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

fn open_fixture(max_bytes: u64) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let directory = dir.path().join("cache").join("covers");
    let store = Arc::new(LibraryStore::open(&dir.path().join("library.sqlite")).unwrap());
    let crypto = Arc::new(Crypto::for_tests());
    let cache =
        ImageDiskCache::with_limit(store.clone(), crypto.clone(), directory.clone(), max_bytes);
    cache.sweep().unwrap();
    Fixture {
        cache,
        store,
        crypto,
        directory,
        _dir: dir,
    }
}

fn list_files(fixture: &Fixture) -> Vec<String> {
    let entries = fs::read_dir(&fixture.directory).unwrap();
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn an_image_is_stored_encrypted_and_read_back_as_fresh() {
    let fixture = open_fixture(1 << 20);
    assert_eq!(fixture.cache.read(URL, NOW_SECS), None);

    fixture
        .cache
        .write(URL, b"\x89PNG image", NOW_SECS)
        .unwrap();

    let cached = fixture.cache.read(URL, NOW_SECS + 60).unwrap();
    assert_eq!(cached.bytes, b"\x89PNG image");
    assert_eq!(cached.freshness, Freshness::Fresh);
    let files = list_files(&fixture);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].len(), 32);
    let stored = fs::read(fixture.directory.join(&files[0])).unwrap();
    assert!(!stored.windows(5).any(|window| window == b"image"));
}

#[test]
fn an_image_turns_stale_after_30_days_and_expires_after_90() {
    let fixture = open_fixture(1 << 20);
    fixture.cache.write(URL, b"image", NOW_SECS).unwrap();

    let read_at = |age_secs: u64| {
        fixture
            .cache
            .read(URL, NOW_SECS + age_secs)
            .unwrap()
            .freshness
    };

    assert_eq!(read_at(FRESH_SECS - 1), Freshness::Fresh);
    assert_eq!(read_at(FRESH_SECS), Freshness::Stale);
    assert_eq!(read_at(STALE_SECS - 1), Freshness::Stale);
    assert_eq!(read_at(STALE_SECS), Freshness::Expired);
}

#[test]
fn a_damaged_file_is_forgotten_so_the_image_is_fetched_again() {
    let fixture = open_fixture(1 << 20);
    fixture.cache.write(URL, b"image", NOW_SECS).unwrap();
    let name = list_files(&fixture).remove(0);
    fs::write(fixture.directory.join(&name), "damaged").unwrap();

    assert_eq!(fixture.cache.read(URL, NOW_SECS), None);

    assert!(list_files(&fixture).is_empty());
    assert!(fixture.store.image_cache_keys().unwrap().is_empty());
}

#[test]
fn an_image_written_under_another_key_is_not_accepted() {
    let fixture = open_fixture(1 << 20);
    fixture.cache.write(URL, b"image", NOW_SECS).unwrap();
    fixture
        .cache
        .write("https://example.com/other.jpg", b"other", NOW_SECS)
        .unwrap();
    let names = list_files(&fixture);
    let first = fs::read(fixture.directory.join(&names[0])).unwrap();
    fs::write(fixture.directory.join(&names[1]), first).unwrap();

    let results =
        [URL, "https://example.com/other.jpg"].map(|url| fixture.cache.read(url, NOW_SECS));

    assert_eq!(results.iter().flatten().count(), 1);
}

#[test]
fn the_least_recently_used_images_go_when_the_cache_is_over_its_limit() {
    let fixture = open_fixture(330);
    let urls = ["https://a/1.jpg", "https://a/2.jpg", "https://a/3.jpg"];
    for (index, url) in urls.iter().enumerate() {
        fixture
            .cache
            .write(url, &[7; 100], NOW_SECS + index as u64)
            .unwrap();
    }
    assert!(fixture.cache.read(urls[0], NOW_SECS + 1000).is_some());

    fixture
        .cache
        .write("https://a/4.jpg", &[7; 100], NOW_SECS + 1001)
        .unwrap();

    assert!(fixture.cache.read(urls[0], NOW_SECS + 1002).is_some());
    assert!(fixture.cache.read(urls[1], NOW_SECS + 1002).is_none());
    assert!(fixture.cache.read(urls[2], NOW_SECS + 1002).is_none());
    assert_eq!(list_files(&fixture).len(), 2);
}

#[test]
fn the_cache_survives_a_restart_and_clears_what_a_crash_left_behind() {
    let fixture = open_fixture(1 << 20);
    fixture.cache.write(URL, b"image", NOW_SECS).unwrap();
    let known = list_files(&fixture).remove(0);
    fs::write(fixture.directory.join("0".repeat(32)), "no row").unwrap();
    fs::write(fixture.directory.join(format!("{known}.0123.part")), "half").unwrap();
    fixture
        .store
        .put_image_cache_entry("1".repeat(32).as_str(), 5, NOW_SECS, 1 << 20)
        .unwrap();

    let restarted = ImageDiskCache::with_limit(
        fixture.store.clone(),
        fixture.crypto.clone(),
        fixture.directory.clone(),
        1 << 20,
    );
    restarted.sweep().unwrap();

    assert_eq!(restarted.read(URL, NOW_SECS).unwrap().bytes, b"image");
    assert_eq!(list_files(&fixture), std::slice::from_ref(&known));
    assert_eq!(fixture.store.image_cache_keys().unwrap(), [known].into());
}

#[test]
fn clearing_removes_every_stored_image() {
    let fixture = open_fixture(1 << 20);
    fixture.cache.write(URL, b"one", NOW_SECS).unwrap();
    fixture
        .cache
        .write("https://example/two.jpg", b"two", NOW_SECS)
        .unwrap();

    fixture.cache.clear().unwrap();

    assert_eq!(fixture.cache.read(URL, NOW_SECS), None);
    assert!(list_files(&fixture).is_empty());
    assert!(fixture.store.image_cache_keys().unwrap().is_empty());
}
