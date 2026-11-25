use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use sone_core::crypto::Crypto;
use sone_core::sealed_file::{hash_name, read_sealed, write_sealed};
use sone_store::LibraryStore;

pub const FRESH_SECS: u64 = 30 * 24 * 60 * 60;
pub const STALE_SECS: u64 = 90 * 24 * 60 * 60;
pub const MAX_CACHE_BYTES: u64 = 1024 * 1024 * 1024;
const PURPOSE: &str = "image-cache";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    Fresh,
    Stale,
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedImage {
    pub bytes: Vec<u8>,
    pub freshness: Freshness,
}

pub struct ImageDiskCache {
    store: Arc<LibraryStore>,
    crypto: Arc<Crypto>,
    directory: PathBuf,
    max_bytes: u64,
    write_lock: Mutex<()>,
}

impl ImageDiskCache {
    pub fn new(store: Arc<LibraryStore>, crypto: Arc<Crypto>, directory: PathBuf) -> Self {
        Self::with_limit(store, crypto, directory, MAX_CACHE_BYTES)
    }

    pub fn with_limit(
        store: Arc<LibraryStore>,
        crypto: Arc<Crypto>,
        directory: PathBuf,
        max_bytes: u64,
    ) -> Self {
        Self {
            store,
            crypto,
            directory,
            max_bytes,
            write_lock: Mutex::new(()),
        }
    }

    fn create_directory(&self) -> io::Result<()> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.directory)
    }

    pub fn sweep(&self) -> io::Result<()> {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.create_directory()?;
        let mut unmatched_keys = self.store.image_cache_keys().map_err(io::Error::other)?;
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_known = entry.file_type()?.is_file() && unmatched_keys.remove(&name);
            if is_known {
                continue;
            }
            if let Err(e) = remove_entry(&entry) {
                log::warn!("[artwork] {name} was not deleted: {e}");
            }
        }
        for key in &unmatched_keys {
            self.store
                .remove_image_cache_entry(key)
                .map_err(io::Error::other)?;
        }
        Ok(())
    }

    pub fn clear(&self) -> io::Result<()> {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        for key in self.store.image_cache_keys().map_err(io::Error::other)? {
            let _ = fs::remove_file(self.directory.join(&key));
            self.store
                .remove_image_cache_entry(&key)
                .map_err(io::Error::other)?;
        }
        Ok(())
    }

    pub fn read(&self, url: &str, now_secs: u64) -> Option<CachedImage> {
        let key = hash_name(&[url]);
        let entry = self.store.image_cache_entry(&key).ok().flatten()?;
        match read_sealed(&self.crypto, &self.directory, &key, PURPOSE) {
            Ok(bytes) => {
                let _ = self.store.touch_image_cache_entry(&key, now_secs);
                Some(CachedImage {
                    bytes,
                    freshness: describe_freshness(now_secs.saturating_sub(entry.stored_at_secs)),
                })
            }
            Err(error) => {
                log::warn!("[artwork] a cached image is unusable: {error}");
                if matches!(
                    error.kind(),
                    io::ErrorKind::InvalidData | io::ErrorKind::NotFound
                ) {
                    self.forget(&key, entry.stored_at_secs);
                }
                None
            }
        }
    }

    pub fn write(&self, url: &str, bytes: &[u8], now_secs: u64) -> io::Result<()> {
        let key = hash_name(&[url]);
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.create_directory()?;
        write_sealed(&self.crypto, &self.directory, &key, PURPOSE, bytes)?;
        let evicted_keys = self
            .store
            .put_image_cache_entry(&key, bytes.len() as u64, now_secs, self.max_bytes)
            .map_err(io::Error::other)?;
        for evicted_key in evicted_keys {
            let _ = fs::remove_file(self.directory.join(evicted_key));
        }
        Ok(())
    }

    pub fn remove(&self, url: &str) {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.remove_key(&hash_name(&[url]));
    }

    fn remove_key(&self, key: &str) {
        let _ = self.store.remove_image_cache_entry(key);
        let _ = fs::remove_file(self.directory.join(key));
    }

    fn forget(&self, key: &str, stored_at_secs: u64) {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let current = self.store.image_cache_entry(key).ok().flatten();
        if current.is_some_and(|entry| entry.stored_at_secs != stored_at_secs) {
            return;
        }
        self.remove_key(key);
    }
}

fn remove_entry(entry: &fs::DirEntry) -> io::Result<()> {
    match entry.file_type()?.is_dir() {
        true => fs::remove_dir_all(entry.path()),
        false => fs::remove_file(entry.path()),
    }
}

fn describe_freshness(age_secs: u64) -> Freshness {
    match age_secs {
        0..FRESH_SECS => Freshness::Fresh,
        FRESH_SECS..STALE_SECS => Freshness::Stale,
        _ => Freshness::Expired,
    }
}
