use std::collections::HashSet;
use std::sync::MutexGuard;

use rusqlite::{params, Connection, OptionalExtension};

use crate::{LibraryStore, StoreError};

const TOUCH_INTERVAL_SECS: u64 = 60;
const TRIM_TARGET_PERCENT: u64 = 98;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageCacheEntry {
    pub size_bytes: u64,
    pub stored_at_secs: u64,
    pub last_used_secs: u64,
}

impl LibraryStore {
    pub fn image_cache_entry(&self, key: &str) -> Result<Option<ImageCacheEntry>, StoreError> {
        Ok(self
            .lock()
            .query_row(
                "SELECT size_bytes, stored_at_secs, last_used_secs
                 FROM image_cache WHERE key = ?1",
                params![key],
                |row| {
                    Ok(ImageCacheEntry {
                        size_bytes: row.get::<_, i64>(0)? as u64,
                        stored_at_secs: row.get::<_, i64>(1)? as u64,
                        last_used_secs: row.get::<_, i64>(2)? as u64,
                    })
                },
            )
            .optional()?)
    }

    pub fn image_cache_keys(&self) -> Result<HashSet<String>, StoreError> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached("SELECT key FROM image_cache")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn put_image_cache_entry(
        &self,
        key: &str,
        size_bytes: u64,
        now_secs: u64,
        max_bytes: u64,
    ) -> Result<Vec<String>, StoreError> {
        let mut connection = self.lock();
        let mut known_total = self.lock_image_cache_total();
        let transaction = connection.transaction()?;
        let previous_bytes = transaction
            .query_row(
                "SELECT size_bytes FROM image_cache WHERE key = ?1",
                params![key],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
            .unwrap_or(0) as u64;
        transaction.execute(
            "INSERT INTO image_cache (key, size_bytes, stored_at_secs, last_used_secs)
             VALUES (?1, ?2, ?3, ?3)
             ON CONFLICT (key) DO UPDATE SET size_bytes = ?2, stored_at_secs = ?3,
                last_used_secs = ?3",
            params![key, size_bytes as i64, now_secs as i64],
        )?;
        let data_version =
            transaction.pragma_query_value(None, "data_version", |row| row.get::<_, i64>(0))?;
        let mut total_bytes = match known_total.take() {
            Some((version, total_bytes)) if version == data_version => {
                (total_bytes + size_bytes).saturating_sub(previous_bytes)
            }
            _ => sum_image_cache_bytes(&transaction)?,
        };
        let mut evicted_keys = Vec::new();
        if total_bytes > max_bytes {
            let target_bytes = max_bytes / 100 * TRIM_TARGET_PERCENT;
            let mut statement = transaction.prepare(
                "SELECT key, size_bytes FROM image_cache WHERE key != ?1
                 ORDER BY last_used_secs, key",
            )?;
            let rows = statement.query_map(params![key], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as u64))
            })?;
            for row in rows {
                if total_bytes <= target_bytes {
                    break;
                }
                let (evicted_key, evicted_bytes) = row?;
                total_bytes -= evicted_bytes;
                evicted_keys.push(evicted_key);
            }
            drop(statement);
            let mut delete = transaction.prepare("DELETE FROM image_cache WHERE key = ?1")?;
            for evicted_key in &evicted_keys {
                delete.execute(params![evicted_key])?;
            }
        }
        transaction.commit()?;
        *known_total = Some((data_version, total_bytes));
        Ok(evicted_keys)
    }

    pub fn touch_image_cache_entry(&self, key: &str, now_secs: u64) -> Result<(), StoreError> {
        self.lock().execute(
            "UPDATE image_cache SET last_used_secs = ?2
             WHERE key = ?1 AND last_used_secs + ?3 <= ?2",
            params![key, now_secs as i64, TOUCH_INTERVAL_SECS as i64],
        )?;
        Ok(())
    }

    pub fn remove_image_cache_entry(&self, key: &str) -> Result<(), StoreError> {
        let connection = self.lock();
        *self.lock_image_cache_total() = None;
        connection.execute("DELETE FROM image_cache WHERE key = ?1", params![key])?;
        Ok(())
    }

    fn lock_image_cache_total(&self) -> MutexGuard<'_, Option<(i64, u64)>> {
        self.image_cache_total
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }
}

fn sum_image_cache_bytes(connection: &Connection) -> Result<u64, StoreError> {
    let sum = connection.query_row("SELECT SUM(size_bytes) FROM image_cache", [], |row| {
        row.get::<_, i64>(0)
    })?;
    Ok(sum as u64)
}

#[cfg(test)]
mod tests {
    use crate::{ImageCacheEntry, LibraryStore};

    #[test]
    fn an_entry_is_stored_replaced_and_removed() {
        let store = LibraryStore::open_in_memory().unwrap();
        assert_eq!(store.image_cache_entry("a").unwrap(), None);

        store.put_image_cache_entry("a", 10, 100, 1000).unwrap();
        store.put_image_cache_entry("a", 20, 200, 1000).unwrap();

        let entry = ImageCacheEntry {
            size_bytes: 20,
            stored_at_secs: 200,
            last_used_secs: 200,
        };
        assert_eq!(store.image_cache_entry("a").unwrap(), Some(entry));
        store.remove_image_cache_entry("a").unwrap();
        assert!(store.image_cache_keys().unwrap().is_empty());
    }

    #[test]
    fn the_least_recently_used_entries_go_first_when_the_total_passes_the_limit() {
        let store = LibraryStore::open_in_memory().unwrap();
        for (key, now_secs) in [("a", 100), ("b", 200), ("c", 300)] {
            assert!(store
                .put_image_cache_entry(key, 40, now_secs, 150)
                .unwrap()
                .is_empty());
        }
        store.touch_image_cache_entry("a", 1000).unwrap();

        let evicted = store.put_image_cache_entry("d", 40, 1001, 150).unwrap();

        assert_eq!(evicted, ["b", "c"]);
        let keys = store.image_cache_keys().unwrap();
        assert_eq!(keys, ["a", "d"].map(String::from).into());
    }

    #[test]
    fn a_touch_within_a_minute_of_the_last_use_is_ignored() {
        let store = LibraryStore::open_in_memory().unwrap();
        store.put_image_cache_entry("a", 1, 100, 1000).unwrap();

        store.touch_image_cache_entry("a", 130).unwrap();
        assert_eq!(
            store
                .image_cache_entry("a")
                .unwrap()
                .unwrap()
                .last_used_secs,
            100
        );

        store.touch_image_cache_entry("a", 160).unwrap();
        assert_eq!(
            store
                .image_cache_entry("a")
                .unwrap()
                .unwrap()
                .last_used_secs,
            160
        );
    }

    #[test]
    fn the_limit_holds_after_entries_are_replaced_and_removed() {
        let store = LibraryStore::open_in_memory().unwrap();
        store.put_image_cache_entry("a", 60, 100, 150).unwrap();
        store.put_image_cache_entry("a", 20, 101, 150).unwrap();

        let evicted = store.put_image_cache_entry("b", 120, 102, 150).unwrap();
        assert!(evicted.is_empty());
        store.remove_image_cache_entry("b").unwrap();

        let evicted = store.put_image_cache_entry("c", 120, 103, 150).unwrap();
        assert!(evicted.is_empty());

        let evicted = store.put_image_cache_entry("d", 60, 104, 150).unwrap();
        assert_eq!(evicted, ["a", "c"]);
    }

    #[test]
    fn the_limit_counts_what_another_connection_stored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.sqlite");
        let store = LibraryStore::open(&path).unwrap();
        store.put_image_cache_entry("a", 60, 100, 150).unwrap();
        let other_store = LibraryStore::open(&path).unwrap();
        other_store
            .put_image_cache_entry("b", 60, 101, 150)
            .unwrap();

        let evicted = store.put_image_cache_entry("c", 60, 102, 150).unwrap();

        assert_eq!(evicted, ["a", "b"]);
    }
}
