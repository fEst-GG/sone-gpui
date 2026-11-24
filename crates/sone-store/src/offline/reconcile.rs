use std::collections::HashSet;

use rusqlite::{params, Transaction};
use tidal_client::tidal_api::FavoriteKind;

use crate::{LibraryStore, StoreError};

fn select_loved_tracks() -> String {
    format!(
        "SELECT CAST(f.item_id AS INTEGER) AS track_id, c.enabled_at_secs, '' AS collection_id,
                ROW_NUMBER() OVER (ORDER BY f.added_at DESC, f.item_id) AS position
         FROM favorites f JOIN offline_collections c ON c.kind = 'loved_tracks'
         WHERE f.kind = '{}'",
        FavoriteKind::Track.as_str()
    )
}

fn select_desired_tracks() -> String {
    format!(
        "{}
         UNION ALL
         SELECT i.track_id, c.enabled_at_secs, c.id, i.position
         FROM offline_collection_items i
         JOIN offline_collections c ON c.kind = i.kind AND c.id = i.collection_id
         WHERE NOT i.is_video",
        select_loved_tracks()
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedTrack {
    pub track_id: u64,
    pub file_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OfflineTrackChanges {
    pub added_ids: Vec<u64>,
    pub removed_tracks: Vec<RemovedTrack>,
}

impl OfflineTrackChanges {
    pub fn is_empty(&self) -> bool {
        self.added_ids.is_empty() && self.removed_tracks.is_empty()
    }
}

impl LibraryStore {
    pub fn reconcile_offline_tracks(
        &self,
        are_favorites_confirmed: bool,
        now_secs: u64,
    ) -> Result<OfflineTrackChanges, StoreError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let removed_tracks = remove_undesired(&transaction, are_favorites_confirmed)?;
        let added_ids = insert_desired(&transaction, now_secs)?;
        mark_loved(&transaction, are_favorites_confirmed)?;
        transaction.commit()?;
        Ok(OfflineTrackChanges {
            added_ids,
            removed_tracks,
        })
    }
}

fn insert_desired(transaction: &Transaction, now_secs: u64) -> Result<Vec<u64>, StoreError> {
    let missing_ids: Vec<i64> = transaction
        .prepare_cached(&format!(
            "SELECT track_id FROM ({})
             WHERE track_id NOT IN (SELECT track_id FROM offline_tracks)
             ORDER BY enabled_at_secs, collection_id, position",
            select_desired_tracks()
        ))?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let mut queue_position: i64 = transaction.query_row(
        "SELECT COALESCE(MAX(queue_position), 0) FROM offline_tracks",
        [],
        |row| row.get(0),
    )?;
    let mut statement = transaction.prepare_cached(
        "INSERT INTO offline_tracks (track_id, queue_position, state, queued_at_secs)
         VALUES (?1, ?2, 'queued', ?3)",
    )?;
    let mut seen_ids = HashSet::new();
    let mut added_ids = Vec::new();
    for track_id in missing_ids {
        if !seen_ids.insert(track_id) {
            continue;
        }
        queue_position += 1;
        statement.execute(params![track_id, queue_position, now_secs as i64])?;
        added_ids.push(track_id as u64);
    }
    Ok(added_ids)
}

fn remove_undesired(
    transaction: &Transaction,
    are_favorites_confirmed: bool,
) -> Result<Vec<RemovedTrack>, StoreError> {
    let mut statement = transaction.prepare_cached(&format!(
        "DELETE FROM offline_tracks
         WHERE track_id NOT IN (SELECT track_id FROM ({}))
           AND (?1 OR NOT is_loved
                OR NOT EXISTS (SELECT 1 FROM offline_collections WHERE kind = 'loved_tracks'))
         RETURNING track_id, file_id",
        select_desired_tracks()
    ))?;
    let rows = statement.query_map(params![are_favorites_confirmed], |row| {
        Ok(RemovedTrack {
            track_id: row.get::<_, i64>(0)? as u64,
            file_id: row.get(1)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn mark_loved(transaction: &Transaction, are_favorites_confirmed: bool) -> Result<(), StoreError> {
    transaction
        .prepare_cached(&format!(
            "UPDATE offline_tracks SET is_loved = track_id IN (SELECT track_id FROM ({}))
             WHERE ?1 OR NOT is_loved",
            select_loved_tracks()
        ))?
        .execute(params![are_favorites_confirmed])?;
    Ok(())
}
