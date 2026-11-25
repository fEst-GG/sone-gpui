use std::collections::{HashMap, HashSet};

use rusqlite::{params, OptionalExtension};
use tidal_client::tidal_api::FavoriteKind;

use super::OfflineCollection;
use crate::{LibraryStore, StoreError};

pub const TRACK_COVER_SIZES: [u32; 1] = [160];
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
    pub removed_file_ids: Vec<String>,
}

impl OfflineCoverChanges {
    pub fn is_empty(&self) -> bool {
        self.added_count == 0 && self.removed_file_ids.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoverGaps {
    pub track_errors: HashMap<u64, Option<String>>,
    pub collections: HashSet<OfflineCollection>,
}

fn make_sizes(sizes: &[u32]) -> String {
    let rows: Vec<_> = sizes
        .iter()
        .map(|size| format!("SELECT {size} AS size"))
        .collect();
    rows.join(" UNION ALL ")
}

fn select_owned_covers() -> String {
    let track_sizes = make_sizes(&TRACK_COVER_SIZES);
    let playlist_sizes = make_sizes(&PLAYLIST_COVER_SIZES);
    let album_sizes = make_sizes(&ALBUM_COVER_SIZES);
    format!(
        "SELECT owner_kind, owner_id, cover_id, size FROM (
            SELECT 'track' AS owner_kind, CAST(t.track_id AS TEXT) AS owner_id,
                   json_extract(i.item, '$.album.cover') AS cover_id, s.size AS size
            FROM offline_collection_items i
            JOIN offline_tracks t ON t.track_id = i.track_id, ({track_sizes}) s
            WHERE NOT i.is_video AND json_valid(i.item)
            UNION
            SELECT 'track', CAST(t.track_id AS TEXT),
                   json_extract(f.item, '$.album.cover'), s.size
            FROM favorites f
            JOIN offline_tracks t ON t.track_id = CAST(f.item_id AS INTEGER), ({track_sizes}) s
            WHERE f.kind = '{tracks}' AND json_valid(f.item)
            UNION
            SELECT 'playlist', c.id,
                   COALESCE(NULLIF(json_extract(c.header, '$.squareImage'), ''),
                            NULLIF(json_extract(c.header, '$.image'), '')),
                   s.size
            FROM offline_collections c, ({playlist_sizes}) s
            WHERE c.kind = 'playlist' AND json_valid(c.header)
            UNION
            SELECT 'album', c.id, json_extract(c.header, '$.cover'), s.size
            FROM offline_collections c, ({album_sizes}) s
            WHERE c.kind = 'album' AND json_valid(c.header)
         )
         WHERE typeof(cover_id) = 'text' AND cover_id != '' AND cover_id NOT LIKE 'http%'
           AND cover_id NOT GLOB '*[^0-9A-Za-z-]*'",
        tracks = FavoriteKind::Track.as_str()
    )
}

impl LibraryStore {
    pub fn reconcile_offline_covers(&self) -> Result<OfflineCoverChanges, StoreError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let wanted = format!(
            "SELECT DISTINCT cover_id, size FROM ({})",
            select_owned_covers()
        );
        let added_count = transaction.execute(
            &format!("INSERT OR IGNORE INTO offline_covers (cover_id, size) {wanted}"),
            [],
        )?;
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
        transaction.commit()?;
        Ok(OfflineCoverChanges {
            added_count,
            removed_file_ids,
        })
    }

    pub fn offline_cover_gaps(&self) -> Result<CoverGaps, StoreError> {
        let connection = self.lock();
        let mut statement = connection.prepare(&format!(
            "SELECT o.owner_kind, o.owner_id, c.error
             FROM ({}) o
             LEFT JOIN offline_covers c ON c.cover_id = o.cover_id AND c.size = o.size
             WHERE c.file_id IS NULL AND COALESCE(c.is_absent, 0) = 0",
            select_owned_covers()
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
