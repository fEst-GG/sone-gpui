use std::collections::{HashMap, HashSet};

use rusqlite::{params, OptionalExtension, Transaction};

use super::cover_selects::{
    select_adopted, select_current, select_new_candidates, select_sizes, select_wanted,
};
use super::OfflineCollection;
use crate::{LibraryStore, StoreError};

pub const TRACK_COVER_SIZES: [u32; 3] = [160, 640, 1280];
pub const PLAYLIST_COVER_SIZES: [u32; 2] = [160, 640];
pub const ALBUM_COVER_SIZES: [u32; 3] = [160, 640, 1280];

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CoverKey {
    pub cover_id: String,
    pub size: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OfflineCoverChanges {
    pub added_count: usize,
    pub adopted_count: usize,
    pub removed_file_ids: Vec<String>,
}

impl OfflineCoverChanges {
    pub fn is_empty(&self) -> bool {
        self.added_count == 0 && self.adopted_count == 0 && self.removed_file_ids.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoverGaps {
    pub track_errors: HashMap<u64, Option<String>>,
    pub collections: HashSet<OfflineCollection>,
}

fn adopt_covers(transaction: &Transaction) -> Result<usize, StoreError> {
    let adopted: Vec<(String, String, String)> = transaction
        .prepare(&select_adopted())?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let mut track_update =
        transaction.prepare("UPDATE offline_tracks SET cover_id = ?2 WHERE track_id = ?1")?;
    let mut collection_update = transaction
        .prepare("UPDATE offline_collections SET cover_id = ?3 WHERE kind = ?1 AND id = ?2")?;
    let adopted_count = adopted.len();
    for (owner_kind, owner_id, cover_id) in adopted {
        match owner_kind.as_str() {
            "track" => track_update.execute(params![owner_id, cover_id])?,
            _ => collection_update.execute(params![owner_kind, owner_id, cover_id])?,
        };
    }
    Ok(adopted_count)
}

impl LibraryStore {
    pub fn reconcile_offline_covers(&self) -> Result<OfflineCoverChanges, StoreError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        transaction.execute(
            &format!(
                "CREATE TEMP TABLE cover_candidates AS {}",
                select_new_candidates()
            ),
            [],
        )?;
        let wanted = select_wanted();
        let added_count = transaction.execute(
            &format!("INSERT OR IGNORE INTO offline_covers (cover_id, size) {wanted}"),
            [],
        )?;
        let adopted_count = adopt_covers(&transaction)?;
        let mut statement = transaction.prepare(&format!(
            "DELETE FROM offline_covers WHERE (cover_id, size) NOT IN ({wanted})
             RETURNING file_id"
        ))?;
        let rows = statement.query_map([], |row| row.get::<_, Option<String>>(0))?;
        let removed_file_ids: Vec<String> = rows
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect();
        drop(statement);
        transaction.execute("DROP TABLE cover_candidates", [])?;
        transaction.commit()?;
        Ok(OfflineCoverChanges {
            added_count,
            adopted_count,
            removed_file_ids,
        })
    }

    pub fn offline_cover_gaps(&self) -> Result<CoverGaps, StoreError> {
        let connection = self.lock();
        let mut statement = connection.prepare(&format!(
            "SELECT o.owner_kind, o.owner_id, c.error
             FROM ({}) o
             JOIN ({}) s ON s.owner_kind = o.owner_kind
             LEFT JOIN offline_covers c ON c.cover_id = o.cover_id AND c.size = s.size
             WHERE c.file_id IS NULL AND COALESCE(c.is_absent, 0) = 0",
            select_current(),
            select_sizes()
        ))?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?;
        let mut gaps = CoverGaps::default();
        for row in rows {
            let (kind, id, error) = row?;
            match kind.as_str() {
                "track" => {
                    if let Ok(track_id) = id.parse() {
                        let slot = gaps.track_errors.entry(track_id).or_default();
                        *slot = slot.take().or(error);
                    }
                }
                "playlist" => {
                    gaps.collections.insert(OfflineCollection::Playlist(id));
                }
                _ => {
                    gaps.collections
                        .extend(id.parse().ok().map(OfflineCollection::Album));
                }
            }
        }
        Ok(gaps)
    }

    pub fn offline_cover_file(&self, key: &CoverKey) -> Result<Option<String>, StoreError> {
        let file_id = self
            .lock()
            .query_row(
                "SELECT file_id FROM offline_covers WHERE cover_id = ?1 AND size = ?2",
                params![key.cover_id, key.size],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?;
        Ok(file_id.flatten())
    }

    pub fn nearest_offline_cover_file(
        &self,
        key: &CoverKey,
    ) -> Result<Option<(CoverKey, String)>, StoreError> {
        let stored = self
            .lock()
            .query_row(
                "SELECT size, file_id FROM offline_covers
                 WHERE cover_id = ?1 AND file_id IS NOT NULL
                 ORDER BY size < ?2, ABS(size - ?2) LIMIT 1",
                params![key.cover_id, key.size],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(stored.map(|(size, file_id)| {
            let stored_key = CoverKey {
                cover_id: key.cover_id.clone(),
                size,
            };
            (stored_key, file_id)
        }))
    }

    pub fn offline_cover_files(&self) -> Result<Vec<(CoverKey, String)>, StoreError> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(
            "SELECT cover_id, size, file_id FROM offline_covers WHERE file_id IS NOT NULL",
        )?;
        let rows = statement.query_map([], |row| {
            let key = CoverKey {
                cover_id: row.get(0)?,
                size: row.get(1)?,
            };
            Ok((key, row.get(2)?))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn offline_cover_file_ids(&self) -> Result<HashSet<String>, StoreError> {
        let files = self.offline_cover_files()?;
        Ok(files.into_iter().map(|(_, file_id)| file_id).collect())
    }

    pub fn list_due_covers(
        &self,
        now_secs: u64,
        limit: usize,
    ) -> Result<Vec<CoverKey>, StoreError> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(
            "SELECT cover_id, size FROM offline_covers
             WHERE file_id IS NULL AND retry_at_secs <= ?1
             ORDER BY attempts, cover_id, size LIMIT ?2",
        )?;
        let rows = statement.query_map(params![now_secs as i64, limit as i64], |row| {
            Ok(CoverKey {
                cover_id: row.get(0)?,
                size: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn next_offline_cover_retry_at_secs(&self) -> Result<Option<u64>, StoreError> {
        Ok(self.lock().query_row(
            "SELECT MIN(retry_at_secs) FROM offline_covers WHERE file_id IS NULL",
            [],
            |row| Ok(row.get::<_, Option<i64>>(0)?.map(|secs| secs as u64)),
        )?)
    }

    pub fn finish_offline_cover(&self, key: &CoverKey, file_id: &str) -> Result<bool, StoreError> {
        let changed_count = self.lock().execute(
            "UPDATE offline_covers SET file_id = ?3, attempts = 0, error = NULL, is_absent = 0
             WHERE cover_id = ?1 AND size = ?2 AND file_id IS NULL",
            params![key.cover_id, key.size, file_id],
        )?;
        Ok(changed_count > 0)
    }

    pub fn fail_offline_cover(
        &self,
        key: &CoverKey,
        error: &str,
        retry_at_secs: u64,
    ) -> Result<u32, StoreError> {
        let attempts = self
            .lock()
            .query_row(
                "UPDATE offline_covers
                 SET attempts = attempts + 1, error = ?3, retry_at_secs = ?4
                 WHERE cover_id = ?1 AND size = ?2 AND file_id IS NULL
                 RETURNING attempts",
                params![key.cover_id, key.size, error, retry_at_secs as i64],
                |row| row.get(0),
            )
            .optional()?;
        Ok(attempts.unwrap_or_default())
    }

    pub fn mark_offline_cover_absent(
        &self,
        key: &CoverKey,
        error: &str,
        retry_at_secs: u64,
    ) -> Result<(), StoreError> {
        self.lock().execute(
            "UPDATE offline_covers
             SET is_absent = 1, attempts = attempts + 1, error = ?3, retry_at_secs = ?4
             WHERE cover_id = ?1 AND size = ?2 AND file_id IS NULL",
            params![key.cover_id, key.size, error, retry_at_secs as i64],
        )?;
        Ok(())
    }

    pub fn offline_cover_attempts(&self, key: &CoverKey) -> Result<u32, StoreError> {
        let attempts = self
            .lock()
            .query_row(
                "SELECT attempts FROM offline_covers WHERE cover_id = ?1 AND size = ?2",
                params![key.cover_id, key.size],
                |row| row.get(0),
            )
            .optional()?;
        Ok(attempts.unwrap_or_default())
    }

    pub fn discard_offline_cover_file(
        &self,
        key: &CoverKey,
        file_id: &str,
    ) -> Result<bool, StoreError> {
        let changed_count = self.lock().execute(
            "UPDATE offline_covers SET file_id = NULL, retry_at_secs = 0
             WHERE cover_id = ?1 AND size = ?2 AND file_id = ?3",
            params![key.cover_id, key.size, file_id],
        )?;
        Ok(changed_count > 0)
    }
}
