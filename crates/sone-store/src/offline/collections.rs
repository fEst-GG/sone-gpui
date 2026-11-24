use rusqlite::{params, OptionalExtension, Row, Transaction};
use serde_json::Value;

use crate::{LibraryStore, StoreError};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum OfflineCollection {
    LovedTracks,
    Playlist(String),
    Album(u64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListedTrack {
    pub position: u32,
    pub track_id: u64,
    pub is_video: bool,
    pub item: Value,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrackList {
    pub header: Value,
    pub tracks: Vec<ListedTrack>,
    pub revision: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackListState {
    pub revision: Option<String>,
    pub synced_at_secs: u64,
}

impl OfflineCollection {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::LovedTracks => "loved_tracks",
            Self::Playlist(_) => "playlist",
            Self::Album(_) => "album",
        }
    }

    pub fn id(&self) -> String {
        match self {
            Self::LovedTracks => String::new(),
            Self::Playlist(uuid) => uuid.clone(),
            Self::Album(id) => id.to_string(),
        }
    }

    fn from_row(row: &Row) -> rusqlite::Result<Option<Self>> {
        let (kind, id): (String, String) = (row.get(0)?, row.get(1)?);
        Ok(match kind.as_str() {
            "loved_tracks" => Some(Self::LovedTracks),
            "playlist" => Some(Self::Playlist(id)),
            _ => id.parse().ok().map(Self::Album),
        })
    }
}

impl LibraryStore {
    pub fn enable_offline(
        &self,
        collection: &OfflineCollection,
        now_secs: u64,
    ) -> Result<(), StoreError> {
        self.lock().execute(
            "INSERT OR IGNORE INTO offline_collections (kind, id, enabled_at_secs)
             VALUES (?1, ?2, ?3)",
            params![collection.kind(), collection.id(), now_secs as i64],
        )?;
        Ok(())
    }

    pub fn disable_offline(&self, collection: &OfflineCollection) -> Result<(), StoreError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        delete_items(&transaction, collection)?;
        transaction.execute(
            "DELETE FROM offline_collections WHERE kind = ?1 AND id = ?2",
            params![collection.kind(), collection.id()],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn disable_all_offline(&self) -> Result<(), StoreError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM offline_collection_items", [])?;
        transaction.execute("DELETE FROM offline_collections", [])?;
        transaction.commit()?;
        Ok(())
    }

    pub fn offline_collections(&self) -> Result<Vec<OfflineCollection>, StoreError> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(
            "SELECT kind, id FROM offline_collections ORDER BY enabled_at_secs, kind, id",
        )?;
        let rows = statement.query_map([], OfflineCollection::from_row)?;
        Ok(rows
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect())
    }

    pub fn track_list_state(
        &self,
        collection: &OfflineCollection,
    ) -> Result<Option<TrackListState>, StoreError> {
        Ok(self
            .lock()
            .query_row(
                "SELECT revision, synced_at_secs FROM offline_collections
                 WHERE kind = ?1 AND id = ?2",
                params![collection.kind(), collection.id()],
                |row| {
                    Ok(TrackListState {
                        revision: row.get(0)?,
                        synced_at_secs: row.get::<_, i64>(1)? as u64,
                    })
                },
            )
            .optional()?)
    }

    pub fn track_list(
        &self,
        collection: &OfflineCollection,
    ) -> Result<Option<TrackList>, StoreError> {
        let connection = self.lock();
        let stored_header: Option<(Option<String>, Option<String>)> = connection
            .query_row(
                "SELECT header, revision FROM offline_collections
                 WHERE kind = ?1 AND id = ?2 AND synced_at_secs > 0",
                params![collection.kind(), collection.id()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((header, revision)) = stored_header else {
            return Ok(None);
        };
        let mut statement = connection.prepare_cached(
            "SELECT position, track_id, is_video, item FROM offline_collection_items
             WHERE kind = ?1 AND collection_id = ?2 ORDER BY position",
        )?;
        let rows = statement.query_map(params![collection.kind(), collection.id()], |row| {
            Ok(ListedTrack {
                position: row.get(0)?,
                track_id: row.get::<_, i64>(1)? as u64,
                is_video: row.get(2)?,
                item: parse_json(row.get(3)?),
            })
        })?;
        Ok(Some(TrackList {
            header: header.map(parse_json).unwrap_or_default(),
            tracks: rows.collect::<Result<_, _>>()?,
            revision,
        }))
    }

    pub fn replace_track_list(
        &self,
        collection: &OfflineCollection,
        list: &TrackList,
        now_secs: u64,
    ) -> Result<bool, StoreError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let is_enabled = transaction.execute(
            "UPDATE offline_collections
             SET header = ?3, revision = ?4, synced_at_secs = ?5
             WHERE kind = ?1 AND id = ?2",
            params![
                collection.kind(),
                collection.id(),
                list.header.to_string(),
                list.revision,
                now_secs as i64
            ],
        )? > 0;
        if !is_enabled {
            return Ok(false);
        }
        delete_items(&transaction, collection)?;
        insert_items(&transaction, collection, &list.tracks)?;
        transaction.commit()?;
        Ok(true)
    }
}

fn parse_json(text: String) -> Value {
    serde_json::from_str(&text).unwrap_or_default()
}

fn delete_items(
    transaction: &Transaction,
    collection: &OfflineCollection,
) -> Result<(), StoreError> {
    transaction.execute(
        "DELETE FROM offline_collection_items WHERE kind = ?1 AND collection_id = ?2",
        params![collection.kind(), collection.id()],
    )?;
    Ok(())
}

fn insert_items(
    transaction: &Transaction,
    collection: &OfflineCollection,
    tracks: &[ListedTrack],
) -> Result<(), StoreError> {
    let mut statement = transaction.prepare_cached(
        "INSERT OR REPLACE INTO offline_collection_items
         (kind, collection_id, position, track_id, is_video, item)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for track in tracks {
        statement.execute(params![
            collection.kind(),
            collection.id(),
            track.position,
            track.track_id as i64,
            track.is_video,
            track.item.to_string()
        ])?;
    }
    Ok(())
}
