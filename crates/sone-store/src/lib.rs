mod account;
mod changes;
mod favorites;
mod folders;
mod image_cache;
mod offline;
mod playlists;
mod preferences;
mod schema;
mod sync_state;

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::Connection;

pub use account::Account;
pub use changes::ItemChanges;
pub use favorites::Favorite;
pub use folders::{Folder, FolderContents, FolderEntry, FolderItem, ROOT_FOLDER_ID};
pub use image_cache::ImageCacheEntry;
pub use offline::{
    CoverGaps, CoverKey, ListedTrack, Normalization, OfflineCollection, OfflineCoverChanges,
    OfflineMedia, OfflinePlay, OfflineState, OfflineTrack, OfflineTrackChanges, PartialFile,
    PlayProgress, RemovedTrack, StoredLyrics, StoredOfflinePlay, TrackList, TrackListState,
    ALBUM_COVER_SIZES, PLAYLIST_COVER_SIZES, TRACK_COVER_SIZES,
};
pub use playlists::Playlist;
pub use sync_state::SyncState;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("library database: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("library database was written by a newer version (schema {0})")]
    NewerSchema(u32),
}

pub struct LibraryStore {
    connection: Mutex<Connection>,
    image_cache_total: Mutex<Option<(i64, u64)>>,
    is_durable: bool,
}

impl LibraryStore {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        Self::from_connection(Connection::open(path)?, true)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::from_connection(Connection::open_in_memory()?, false)
    }

    pub fn is_durable(&self) -> bool {
        self.is_durable
    }

    fn from_connection(mut connection: Connection, is_durable: bool) -> Result<Self, StoreError> {
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        schema::migrate(&mut connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
            image_cache_total: Mutex::new(None),
            is_durable,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.connection.lock().unwrap_or_else(|e| e.into_inner())
    }
}
