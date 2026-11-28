mod collections;
mod cover_selects;
mod covers;
mod lyrics;
mod plays;
mod reconcile;
mod tracks;

pub use collections::{ListedTrack, OfflineCollection, TrackList, TrackListState};
pub use covers::{
    CoverGaps, CoverKey, OfflineCoverChanges, ALBUM_COVER_SIZES, PLAYLIST_COVER_SIZES,
    TRACK_COVER_SIZES,
};
pub use lyrics::StoredLyrics;
pub use plays::{OfflinePlay, PlayProgress, StoredOfflinePlay};
pub use reconcile::{OfflineTrackChanges, RemovedTrack};
pub use tracks::{Normalization, OfflineMedia, OfflineState, OfflineTrack, PartialFile};

#[cfg(test)]
mod cover_tests;
#[cfg(test)]
mod lyrics_tests;
#[cfg(test)]
mod plays_tests;
#[cfg(test)]
mod tests;
