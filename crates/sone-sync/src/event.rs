use sone_core::ErrorKind;
use sone_store::ItemChanges;
use tidal_client::tidal_api::FavoriteKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CollectionKind {
    Favorites(FavoriteKind),
    Library,
    TrackLists,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionChanged {
    pub kind: CollectionKind,
    pub changes: ItemChanges,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollectionEvent {
    Changed(CollectionChanged),
    AccountChanged,
    Synced,
    SyncFailed(ErrorKind),
}
